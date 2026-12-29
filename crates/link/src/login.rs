//! One login to a server: the system's own ssh as a background master, and the control socket that it offers.
pub(crate) use crate::channel::down;
pub use crate::mux::{Mux, Session};
use crate::{command::run, folder::Folder, held, program::Program, ssh::Options};
use base::machine::{Fault, Kind, Output};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::{Instant, timeout, timeout_at},
};

/// For anything that joins a login already made. If that login is gone it fails, and never makes a new one that would forward your keys or run commands from your config.
const JOIN: [&str; 7] =
    ["ControlMaster=no", "BatchMode=yes", "ClearAllForwardings=yes", "ForwardAgent=no", "ForwardX11=no", "PermitLocalCommand=no", "ProxyCommand=false"];
/// How long a spare login has. It never asks for a password, so there is nobody to wait for.
const SPARE: Duration = Duration::from_secs(10);
/// How much of what ssh says is kept.
const SAID: usize = 4000;

fn words(all: &[&str]) -> impl Iterator<Item = String> {
    all.iter().map(|w| w.to_string())
}

/// What ssh is told to do for a login.
pub fn master_args(host: &str, options: &Options, ctl: &str, quiet: bool) -> Vec<String> {
    let mut args = options.args.clone();
    // A user's config may force a terminal or a start-up command on a host. Either would corrupt our background commands.
    args.extend(words(&["-M", "-S", ctl, "-N", "-T", "-o", "RemoteCommand=none"]));
    args.extend(words(&["-o", "ControlPersist=no", "-o", "Compression=no", "-o", "ForwardAgent=no", "-o", "ForwardX11=no"]));
    args.extend(words(&["-o", "ClearAllForwardings=yes", "-o", "PermitLocalCommand=no"]));
    args.extend(["-o".into(), format!("ServerAliveInterval={}", options.alive_interval)]);
    args.extend(words(&["-o", "ServerAliveCountMax=3", "-o", "ConnectTimeout=10"]));
    if quiet {
        args.extend(words(&["-o", "BatchMode=yes"]));
    }
    args.extend(words(&["--", host]));
    args
}

/// What ssh is told for a terminal on a login that is there already.
pub fn shell_args(host: &str, options: &Options, ctl: &str) -> Vec<String> {
    let mut args: Vec<String> = words(&["-tt", "-e", "none"]).collect();
    args.extend_from_slice(&options.args);
    args.extend(words(&["-S", ctl]));
    args.extend(JOIN.iter().flat_map(|o| ["-o".to_string(), o.to_string()]));
    args.extend(words(&["-o", "RemoteCommand=none", "--", host]));
    args
}

/// Where the control sockets of one link are.
pub struct Place {
    folder: Folder,
    count: AtomicU32,
}

/// The control socket of one login.
pub type Door = PathBuf;

impl Place {
    pub fn new() -> io::Result<Self> {
        Ok(Self { folder: Folder::new()?, count: AtomicU32::new(0) })
    }

    pub fn first(&self) -> Door {
        self.folder.path().join("c0")
    }

    pub fn next(&self) -> Door {
        self.folder.path().join(format!("c{}", self.count.fetch_add(1, Relaxed)))
    }

    pub fn remove(&self) {
        self.folder.remove();
    }
}

pub struct Login {
    pub mux: Mux,
    ssh: Mutex<Option<Program>>,
}

impl Login {
    /// Logs in and waits until the control socket answers. Dropping this future ends the attempt.
    pub async fn make(host: &str, options: &Options, ctl: Door, spare: bool) -> Result<Self, Fault> {
        let quiet = options.batch || spare;
        let asks = !quiet && options.env.is_none(); // then ssh asks its questions in the terminal that the app was started from
        let mut command = Command::new("ssh");
        command.args(master_args(host, options, &ctl.to_string_lossy(), quiet));
        command.stdin(if asks { Stdio::inherit() } else { Stdio::null() }).stdout(Stdio::null()).stderr(Stdio::piped());
        command.envs(options.env.iter().flatten().map(|(k, v)| (k, v))); // carries the app's password prompt
        let mut ssh = Program::start(&mut command, false).map_err(|e| failed(&format!("the ssh program did not start ({e})")))?;
        let said = Arc::new(Mutex::new(String::new()));
        let stderr = ssh.child().and_then(|c| c.stderr.take());
        let mut listener = tokio::spawn(listen(stderr, said.clone(), asks));

        let deadline = Instant::now() + if spare { SPARE } else { options.connect_timeout };
        loop {
            if ssh.pid().is_none() {
                let _ = timeout(Duration::from_millis(300), &mut listener).await; // its last words are the reason
                return Err(failed(held(&said).trim()));
            }
            if ctl.exists()
                && let Ok(Ok(mux)) = timeout_at(deadline, Mux::connect(&ctl)).await
            {
                return Ok(Self { mux, ssh: Mutex::new(Some(ssh)) });
            }
            if Instant::now() > deadline {
                return Err(Fault::new(Kind::Timeout, "ssh timed out"));
            }
            let _ = timeout(Duration::from_millis(50), ssh.wait()).await;
        }
    }

    pub fn pid(&self) -> Option<u32> {
        held(&self.ssh).as_ref()?.pid()
    }

    /// Kills ssh. The control socket closes with it, and that is how the rest finds out.
    pub fn kill(&self) {
        if let Some(ssh) = &*held(&self.ssh) {
            ssh.kill();
        }
    }

    /// Logs out, whoever still holds this.
    pub fn end(&self) {
        self.mux.close();
        held(&self.ssh).take();
    }

    /// Whether this login delivers 32 KB. A result of 255 is ssh's own way to say that it failed.
    pub async fn delivers(&self) -> bool {
        let done = run(&self.mux, "head -c 32768 /dev/zero", None, base::machine::MOST).await;
        matches!(done, Ok(Output { code: Some(code), .. }) if code != 255)
    }
}

impl Drop for Login {
    fn drop(&mut self) {
        self.end();
    }
}

fn failed(why: &str) -> Fault {
    Fault::new(Kind::Other, format!("ssh could not connect: {}", if why.is_empty() { "exited" } else { why }))
}

/// Keeps the end of what ssh says. It has to be read for as long as ssh runs, or ssh would stop when nobody takes its words.
async fn listen(from: Option<impl AsyncRead + Unpin>, said: Arc<Mutex<String>>, aloud: bool) {
    let Some(mut from) = from else { return };
    let mut buf = [0; 4096];
    while let Ok(n @ 1..) = from.read(&mut buf).await {
        if aloud {
            let _ = std::io::stderr().write_all(&buf[..n]);
        }
        let mut said = held(&said);
        said.push_str(&String::from_utf8_lossy(&buf[..n]));
        if let Some((cut, _)) = said.char_indices().rev().nth(SAID) {
            let next = said[cut..].chars().next().map_or(0, char::len_utf8);
            said.drain(..cut + next);
        }
    }
}

/// The path as ssh takes it.
pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
