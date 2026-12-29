//! Windows: programs are put in a job, which ends everything in it when the app lets go of it. That also happens when the app crashes.
use std::{io, process::ExitStatus};
use tokio::process::{Child, Command};
use win32job::{ExtendedLimitInfo, Job};

pub const NO_WINDOW: u32 = 0x0800_0000;

/// A command in the words of a shell.
pub fn shell(command: &str) -> Command {
    let mut cmd = Command::new("cmd.exe");
    // With /S it takes the outer quote marks away and leaves the rest as it is.
    cmd.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\""));
    cmd
}

/// The jobs end with the app, so there is nothing to do here.
pub fn kill_all() {}

pub struct Program {
    child: Child,
    job: Option<Job>,
}

impl Program {
    /// `family`: what the program starts itself ends with it.
    pub fn start(command: &mut Command, family: bool) -> io::Result<Self> {
        super::quiet(command);
        let job = Job::create_with_limit_info(ExtendedLimitInfo::new().limit_kill_on_job_close()).map_err(io::Error::other)?;
        let child = command.kill_on_drop(true).spawn()?;
        if let Some(handle) = child.raw_handle()
            && let Err(e) = job.assign_process(handle as isize)
            && family
        {
            return Err(io::Error::other(e));
        }
        Ok(Self { child, job: Some(job) })
    }

    pub fn child(&mut self) -> Option<&mut Child> {
        Some(&mut self.child)
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.wait().await;
        self.job = None;
        status
    }
}
