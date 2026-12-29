//! A machine is where a space's apps run: a server over SSH, or this computer.
//! The other parts only know this trait, so they can be tested against a pretend machine.
use std::{fmt, future::Future, pin::Pin};
use tokio::io::{AsyncRead, AsyncWrite};

pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A connection to a port, whatever carries it.
pub trait Wire: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Wire for T {}

/// Why something could not be done. The words are shown to people, the kind is for the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub kind: Kind,
    pub words: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The SSH connection is gone.
    Down,
    /// Nothing answered in time.
    Timeout,
    /// The server could not open the port. The number is SSH's own reason: 2 means that nothing listens there.
    Open(u32),
    /// The server said no to a command or a service.
    Refused,
    /// The other side broke the rules of the connection.
    Broken,
    /// The access rules do not allow it. A port is given when allowing that port would help.
    Blocked(Option<u16>),
    Other,
}

impl Fault {
    pub fn new(kind: Kind, words: impl Into<String>) -> Self {
        Self { kind, words: words.into() }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.words)
    }
}

impl std::error::Error for Fault {}

/// What a command printed. `code` is empty when it was cut off or the connection went away.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub code: Option<u32>,
    pub out: Vec<u8>,
    pub errors: Vec<u8>,
}

/// A command that goes on until it is told to stop. Reading the wire gives what it prints, writing to it feeds it, and dropping it ends the command.
pub struct Running {
    pub wire: Box<dyn Wire>,
    /// The command's result, or nothing when it was cut off.
    pub ended: Later<'static, Option<u32>>,
}

/// The most a command may print unless a caller asks for less: a server gone wild must not fill this computer's memory.
pub const MOST: usize = 8_000_000;

pub trait Machine: Send + Sync {
    fn up(&self) -> bool;
    /// Connects to a port as seen from that machine.
    fn open<'a>(&'a self, host: &'a str, port: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>>;
    /// Runs one command there, with an optional text to read, and stops it once it has printed `most` bytes.
    fn run<'a>(&'a self, command: &'a str, input: Option<&'a [u8]>, most: usize) -> Later<'a, Result<Output, Fault>>;
    /// Starts a command that goes on. A pretend machine in a test may leave this out.
    fn start<'a>(&'a self, command: &'a str) -> Later<'a, Result<Running, Fault>> {
        let _ = command;
        Box::pin(async { Err(Fault::new(Kind::Refused, "this machine cannot keep a command running")) })
    }
    /// Starts a service that the machine offers by name, such as `sftp` for its files. A pretend machine in a test may leave this out.
    fn service<'a>(&'a self, name: &'a str) -> Later<'a, Result<Running, Fault>> {
        let _ = name;
        Box::pin(async { Err(Fault::new(Kind::Refused, "this machine offers no services")) })
    }
}
