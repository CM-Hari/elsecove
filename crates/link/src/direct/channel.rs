//! One channel on the login: a connection to a port, a command, a service or a terminal.
use super::down;
use crate::held;
use base::machine::{Fault, Later};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Sig, client::Msg};
use std::{
    io,
    pin::{Pin, pin},
    sync::{Arc, Mutex, MutexGuard},
    task::{Context, Poll, Waker},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf},
    sync::{mpsc, oneshot},
    time::timeout,
};

/// What may lie between the server and a slow reader, besides the window that the server has.
const BETWEEN: usize = 65536;
/// How many pieces of a command's error output are kept. The rest is thrown away.
const ERRORS: usize = 200;
/// How long to wait for a command's result once it has nothing more to say.
const LATE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct State {
    errors: Vec<u8>,
    pieces: usize,
    /// The connection went away in the middle. Half an answer must not look like a whole one.
    failed: bool,
    /// The server closed the channel, so there is nobody to write to.
    over: bool,
    writer: Option<Waker>,
}

type Shared = Arc<Mutex<State>>;

/// A connection to a port, or what a command reads and prints. Dropping it closes it, and stops the command.
pub struct Channel {
    from: DuplexStream,
    to: Pin<Box<dyn AsyncWrite + Send>>,
    state: Shared,
    /// New sizes for a terminal. When this is dropped, nobody wants the channel any more.
    sizes: mpsc::UnboundedSender<(u16, u16)>,
}

impl Channel {
    /// What the command has printed as errors so far, up to 200 pieces of it.
    pub fn errors(&self) -> Vec<u8> {
        std::mem::take(&mut self.state().errors)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        held(&self.state)
    }
}

/// A command or a service of the server that is running.
pub struct Session {
    /// Carries what it prints, and what it is given to read.
    pub channel: Channel,
    pub ended: Later<'static, Option<u32>>,
}

impl Session {
    /// `command`: the server can still have a result to tell after its last word, and there is something to stop.
    pub(super) fn new(channel: russh::Channel<Msg>, command: bool) -> Self {
        let (from, to) = channel.split();
        let ((near, far), (sizes, wanted), (tell, told)) = (tokio::io::duplex(BETWEEN), mpsc::unbounded_channel(), oneshot::channel());
        let state = Shared::default();
        let channel = Channel { from: near, to: Box::pin(to.make_writer()), state: state.clone(), sizes };
        tokio::spawn(async move {
            let code = serve(from, to, far, &state, wanted, command).await;
            let mut s = held(&state);
            s.over = true;
            if let Some(w) = s.writer.take() {
                w.wake();
            }
            drop(s);
            let _ = tell.send(code);
        });
        Self { channel, ended: Box::pin(async move { told.await.ok().flatten() }) }
    }
}

/// Hands on what the server says, until it is done or nobody wants it any more. Gives the command's result.
async fn serve(
    from: ChannelReadHalf,
    to: ChannelWriteHalf<Msg>,
    into: DuplexStream,
    state: &Shared,
    mut sizes: mpsc::UnboundedReceiver<(u16, u16)>,
    command: bool,
) -> Option<u32> {
    let mut heard = pin!(hear(from, into, state, command));
    let code = loop {
        tokio::select! {
            code = &mut heard => break code,
            size = sizes.recv() => match size {
                Some((cols, rows)) => {
                    let _ = to.window_change(cols.into(), rows.into(), 0, 0).await;
                }
                None => {
                    // Closing the channel alone does not end a command that prints nothing, so it is also told to stop.
                    if command {
                        let _ = to.signal(Sig::TERM).await;
                    }
                    break None;
                }
            },
        }
    };
    let _ = to.close().await;
    code
}

async fn hear(mut from: ChannelReadHalf, mut into: DuplexStream, state: &Shared, command: bool) -> Option<u32> {
    let mut code = None;
    let mut ended = false;
    loop {
        let next = if ended { timeout(LATE, from.wait()).await.unwrap_or(Some(ChannelMsg::Close)) } else { from.wait().await };
        match next {
            Some(ChannelMsg::Data { data }) if !ended => {
                if into.write_all(&data).await.is_err() {
                    return None; // nobody reads it any more
                }
            }
            Some(ChannelMsg::ExtendedData { data, .. }) => {
                let s = &mut *held(state);
                if s.pieces < ERRORS {
                    s.pieces += 1;
                    s.errors.extend_from_slice(&data);
                }
            }
            Some(ChannelMsg::ExitStatus { exit_status }) => code = Some(exit_status),
            // The server closing its side means that the connection is finished. Without this, a connection that the dev server dropped while idle
            // looks usable, and the next request sent on it never gets an answer.
            Some(ChannelMsg::Eof) => {
                ended = true;
                let _ = into.shutdown().await;
                if !command {
                    return None;
                }
            }
            Some(ChannelMsg::Close) => return code,
            Some(_) => {}
            None => {
                held(state).failed = !ended;
                return code;
            }
        }
    }
}

fn error(fault: &Fault) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, fault.clone())
}

impl AsyncRead for Channel {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let done = Pin::new(&mut self.from).poll_read(cx, buf);
        if matches!(done, Poll::Ready(Ok(()))) && buf.filled().len() == before && buf.remaining() > 0 && self.state().failed {
            return Poll::Ready(Err(error(&down())));
        }
        done
    }
}

impl AsyncWrite for Channel {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        {
            let mut s = self.state();
            if s.failed {
                return Poll::Ready(Err(error(&down())));
            }
            if s.over {
                return Poll::Ready(Err(io::Error::new(io::ErrorKind::ConnectionReset, "closed by server")));
            }
            s.writer = Some(cx.waker().clone());
        }
        if data.is_empty() {
            return Poll::Ready(Ok(0));
        }
        self.to.as_mut().poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(())) // everything written is on its way already
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.state().over {
            return Poll::Ready(Ok(()));
        }
        self.to.as_mut().poll_shutdown(cx).map(|_| Ok(()))
    }
}

/// The person's own shell on the server.
pub struct Terminal(pub Session);

impl Terminal {
    pub fn resizer(&self) -> impl Fn(u16, u16) + Send + 'static {
        let sizes = self.0.channel.sizes.downgrade();
        move |cols, rows| {
            if let Some(sizes) = sizes.upgrade() {
                let _ = sizes.send((cols, rows));
            }
        }
    }
}
