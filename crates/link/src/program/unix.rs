//! Mac and Linux: a program gets a signal, and so does everything that it has started itself.
use crate::held;
use rustix::process::{Pid, Signal, kill_process, kill_process_group, test_kill_process_group};
use std::{collections::BTreeSet, io, process::ExitStatus, sync::Mutex, time::Duration};
use tokio::{
    process::{Child, Command},
    runtime::Handle,
    time::{Instant, sleep, timeout_at},
};

/// How long a program has to end by itself.
const POLITE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Target {
    pid: i32,
    /// Also everything that it has started itself.
    family: bool,
}

impl Target {
    /// Whether anything that the program has started is still there.
    fn has_family(self) -> bool {
        self.family && Pid::from_raw(self.pid).is_some_and(|pid| test_kill_process_group(pid).is_ok())
    }

    fn signal(self, signal: Signal) {
        if let Some(pid) = Pid::from_raw(self.pid) {
            let _ = if self.family { kill_process_group(pid, signal) } else { kill_process(pid, signal) };
        }
    }
}

static RUNNING: Mutex<BTreeSet<Target>> = Mutex::new(BTreeSet::new());

pub fn kill_all() {
    for target in &*held(&RUNNING) {
        target.signal(Signal::KILL);
    }
}

/// Keeps a program on the list above for as long as it can be running.
struct Listed(Target);

impl Drop for Listed {
    fn drop(&mut self) {
        held(&RUNNING).remove(&self.0);
    }
}

/// A command in the words of a shell.
pub fn shell(command: &str) -> Command {
    let mut sh = Command::new("/bin/sh");
    sh.args(["-c", command]);
    sh
}

pub struct Program(Option<Inside>);

struct Inside {
    child: Child,
    listed: Listed,
    runtime: Handle,
    /// It was told to end before it was done.
    ending: bool,
}

impl Drop for Inside {
    /// The last resort, also when the app itself is ending and there is no time to wait.
    fn drop(&mut self) {
        if self.child.id().is_some() || (self.ending && self.listed.0.family) {
            self.listed.0.signal(Signal::KILL);
        }
    }
}

impl Program {
    /// `family`: what the program starts itself ends with it.
    pub fn start(command: &mut Command, family: bool) -> io::Result<Self> {
        if family {
            command.process_group(0);
        }
        let child = command.kill_on_drop(true).spawn()?;
        let pid = child.id().and_then(|n| i32::try_from(n).ok()).ok_or(io::ErrorKind::Other)?;
        let target = Target { pid, family };
        held(&RUNNING).insert(target);
        Ok(Self(Some(Inside { child, listed: Listed(target), runtime: Handle::current(), ending: false })))
    }

    pub fn child(&mut self) -> Option<&mut Child> {
        self.0.as_mut().map(|i| &mut i.child)
    }

    /// `None` when the program has ended.
    #[cfg(not(feature = "direct"))]
    pub fn pid(&self) -> Option<u32> {
        self.0.as_ref()?.child.id()
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        match &mut self.0 {
            Some(i) => i.child.wait().await,
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    #[cfg(not(feature = "direct"))]
    pub fn kill(&self) {
        if let Some(i) = &self.0
            && i.child.id().is_some()
        {
            i.listed.0.signal(Signal::KILL);
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let Some(mut program) = self.0.take() else { return };
        if program.child.id().is_none() {
            return; // its number may belong to another program by now
        }
        program.ending = true;
        let target = program.listed.0;
        target.signal(Signal::TERM);
        // If the app is ending, this task is dropped at once, and that kills the program.
        program.runtime.clone().spawn(async move {
            let late = Instant::now() + POLITE;
            let _ = timeout_at(late, program.child.wait()).await;
            while target.has_family() && Instant::now() < late {
                sleep(Duration::from_millis(20)).await;
            }
            drop(program);
        });
    }
}
