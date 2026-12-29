//! This computer as a machine: its own ports, and commands through its own shell.
use crate::{
    command::{both, gather},
    program::{Program, shell},
};
use base::machine::{Fault, Kind, Later, Machine, Output, Running, Wire};
use std::{
    io::{self, ErrorKind},
    pin::Pin,
    process::Stdio,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpStream,
    process::{ChildStdin, ChildStdout},
    sync::oneshot,
    time::timeout,
};

/// How much of a command's error output is kept.
const ERRORS: usize = 1 << 20;

pub struct ThisComputer {
    /// How long a command may take before it is stopped.
    pub patience: Duration,
}

impl Default for ThisComputer {
    fn default() -> Self {
        Self { patience: Duration::from_secs(8) }
    }
}

fn broken(e: io::Error) -> Fault {
    Fault::new(Kind::Other, format!("the command did not start ({e})"))
}

/// The same faults that a server gives, so that nobody has to care where a port is.
async fn open(host: &str, port: u16) -> Result<TcpStream, Fault> {
    let nothing = || Fault::new(Kind::Open(2), "Connection refused");
    match timeout(Duration::from_secs(15), TcpStream::connect((host, port))).await {
        Err(_) => Err(Fault::new(Kind::Timeout, format!("no answer from {host}:{port}"))),
        Ok(Err(e)) if e.kind() == ErrorKind::ConnectionRefused => Err(nothing()),
        Ok(Err(e)) => Err(Fault::new(Kind::Open(2), e.to_string())),
        Ok(Ok(wire)) => {
            // The system may pick the very port that is asked for as its own end. Then nobody listens there, and we would talk to ourselves.
            if wire.local_addr().ok() == wire.peer_addr().ok() {
                return Err(nothing());
            }
            let _ = wire.set_nodelay(true);
            Ok(wire)
        }
    }
}

async fn run(command: &str, input: Option<&[u8]>, most: usize, patience: Duration) -> Result<Output, Fault> {
    let mut program = Program::start(shell(command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()), true).map_err(broken)?;
    let Some((stdin, Some(mut stdout), Some(mut stderr))) = program.child().map(|c| (c.stdin.take(), c.stdout.take(), c.stderr.take())) else {
        return Err(broken(ErrorKind::BrokenPipe.into()));
    };
    let mut output = Output::default();
    let work = async {
        let feed = async {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                let _ = stdin.write_all(input).await;
            }
        };
        let errors = async {
            let mut buf = [0; 8192];
            while let Ok(n @ 1..) = stderr.read(&mut buf).await {
                let room = ERRORS.saturating_sub(output.errors.len()).min(n);
                output.errors.extend_from_slice(&buf[..room]);
            }
            Ok(())
        };
        let out = async { if gather(&mut stdout, most, &mut output.out).await { Ok(()) } else { Err(()) } };
        let whole = both(feed, async { tokio::try_join!(out, errors) }).await;
        if whole.is_err() {
            return None;
        }
        program.wait().await.ok()?.code()
    };
    let code = timeout(patience, work).await.ok().flatten();
    output.code = code.and_then(|c| u32::try_from(c).ok());
    Ok(output)
}

/// A command's output and input as one connection. The command ends when this is dropped.
struct Pipes {
    stdout: ChildStdout,
    stdin: Option<ChildStdin>,
    _held: oneshot::Sender<()>,
}

fn start(command: &str) -> Result<Running, Fault> {
    let mut program = Program::start(shell(command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()), true).map_err(broken)?;
    let Some((stdin, Some(stdout))) = program.child().map(|c| (c.stdin.take(), c.stdout.take())) else {
        return Err(broken(ErrorKind::BrokenPipe.into()));
    };
    let ((held, dropped), (tell, ended)) = (oneshot::channel::<()>(), oneshot::channel());
    tokio::spawn(async move {
        let code = tokio::select! {
            status = program.wait() => status.ok().and_then(|s| s.code()).and_then(|c| u32::try_from(c).ok()),
            _ = dropped => None,
        };
        let _ = tell.send(code);
    });
    Ok(Running { wire: Box::new(Pipes { stdout, stdin, _held: held }), ended: Box::pin(async move { ended.await.ok().flatten() }) })
}

impl AsyncRead for Pipes {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(cx, buf)
    }
}

impl AsyncWrite for Pipes {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        match &mut self.stdin {
            Some(stdin) => Pin::new(stdin).poll_write(cx, data),
            None => Poll::Ready(Err(ErrorKind::BrokenPipe.into())),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stdin.as_mut().map_or(Poll::Ready(Ok(())), |stdin| Pin::new(stdin).poll_flush(cx))
    }

    /// Closing a pipe is the only way to tell a command that nothing more comes.
    fn poll_shutdown(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stdin = None;
        Poll::Ready(Ok(()))
    }
}

impl Machine for ThisComputer {
    fn up(&self) -> bool {
        true
    }

    fn open<'a>(&'a self, host: &'a str, port: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async move { Ok(Box::new(open(host, port).await?) as Box<dyn Wire>) })
    }

    fn run<'a>(&'a self, command: &'a str, input: Option<&'a [u8]>, most: usize) -> Later<'a, Result<Output, Fault>> {
        Box::pin(run(command, input, most, self.patience))
    }

    fn start<'a>(&'a self, command: &'a str) -> Later<'a, Result<Running, Fault>> {
        Box::pin(async move { start(command) })
    }
}
