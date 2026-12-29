//! One channel on the login: a connection to a port, a command or a service. Many of these share one control socket.
use crate::{
    held,
    mux::Hub,
    packet::{self, ADJUST, CLOSE, DATA, EOF, REQUEST},
};
use base::machine::{Fault, Kind};
use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    task::{Context, Poll, Waker},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{oneshot, watch},
    time::Instant,
};

/// How far past its room a server may go before it is cut off.
const SLACK: i64 = 65536;
/// How many pieces of a command's error output are kept. The rest is thrown away.
const ERRORS: usize = 200;
/// How long to wait for a command's result once its channel is closed.
const LATE: Duration = Duration::from_secs(3);

/// What is known about the result of a command.
#[derive(Clone, Copy)]
pub(crate) enum Ending {
    Running,
    /// The channel closed at this moment, and the result may still follow.
    Closed(Instant),
    Known(Option<u32>),
}

/// Tells the one who asked for the channel whether there is one.
type Told = oneshot::Sender<Result<(), Fault>>;

pub(crate) struct Line {
    pub id: u32,
    what: String,
    hub: Arc<Hub>,
    state: Mutex<State>,
    result: watch::Sender<Ending>,
}

#[derive(Default)]
struct State {
    /// The server's own number for this channel, once it has agreed to open it.
    remote: Option<u32>,
    /// What to ask for once the channel is open: a command or a service.
    ask: Option<Vec<u8>>,
    /// It was asked for a command or a service, so there is something to stop.
    asked: bool,
    told: Option<Told>,
    /// Nobody is waiting for this channel any more, so it is closed as soon as it opens.
    unwanted: bool,

    /// How much the server will still take, and how much of it in one packet.
    credit: u64,
    piece: usize,

    /// What arrived and was not read yet. `offset` is how much of the first piece was.
    waiting: VecDeque<Vec<u8>>,
    offset: usize,
    size: usize,
    /// What the server may still send. Below zero it has sent more than it was allowed to.
    room: i64,
    /// What was read since the server was last given more room.
    taken: usize,

    /// The server has nothing more to say.
    ended: bool,
    /// We have nothing more to say.
    finished: bool,
    /// We closed the channel. What was read before that can still be taken.
    closed: bool,
    /// The server closed it while something was waiting to be written.
    interrupted: bool,
    failed: Option<Fault>,

    errors: Vec<u8>,
    pieces: usize,
    reader: Option<Waker>,
    writer: Option<Waker>,
}

impl State {
    fn wake(&mut self) {
        for w in [self.reader.take(), self.writer.take()].into_iter().flatten() {
            w.wake();
        }
    }

    fn keep(&mut self, data: &[u8]) {
        self.size += data.len();
        // Many tiny pieces are put together, because each piece costs more memory than what is in it.
        match self.waiting.back_mut() {
            Some(last) if data.len() < 4096 && last.len() < 16384 => last.extend_from_slice(data),
            _ => self.waiting.push_back(data.to_vec()),
        }
    }

    fn take(&mut self, buf: &mut ReadBuf<'_>) {
        while buf.remaining() > 0
            && let Some(first) = self.waiting.front()
        {
            let n = buf.remaining().min(first.len() - self.offset);
            buf.put_slice(&first[self.offset..self.offset + n]);
            (self.offset, self.size, self.taken) = (self.offset + n, self.size - n, self.taken + n);
            if self.offset == first.len() {
                self.waiting.pop_front();
                self.offset = 0;
            }
        }
    }

    fn forget(&mut self) {
        self.waiting = VecDeque::new();
        (self.offset, self.size) = (0, 0);
    }
}

impl Line {
    pub fn new(id: u32, what: String, hub: Arc<Hub>, ask: Option<Vec<u8>>) -> (Arc<Self>, oneshot::Receiver<Result<(), Fault>>) {
        let (told, answer) = oneshot::channel();
        let state = State { room: i64::from(hub.window), asked: ask.is_some(), ask, told: Some(told), ..State::default() };
        (Arc::new(Self { id, what, hub, state: Mutex::new(state), result: watch::Sender::new(Ending::Running) }), answer)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        held(&self.state)
    }

    fn send(&self, state: &State, kind: u8, body: &[&[u8]]) {
        if let Some(remote) = state.remote {
            self.hub.send(|out| {
                let remote = remote.to_be_bytes();
                let mut all = vec![&remote[..]];
                all.extend_from_slice(body);
                packet::put(out, kind, &all);
            });
        }
    }

    fn know(&self, result: Option<u32>) {
        self.result.send_if_modified(|r| {
            !matches!(r, Ending::Known(_)) && {
                *r = Ending::Known(result);
                true
            }
        });
    }

    fn close(&self, s: &mut State) {
        if !s.closed {
            s.closed = true;
            self.send(s, CLOSE, &[]);
            self.result.send_if_modified(|r| {
                matches!(r, Ending::Running) && {
                    *r = Ending::Closed(Instant::now());
                    true
                }
            });
        }
        s.wake();
    }

    /// Only the reader makes room again, so a slow tab cannot fill memory.
    fn make_room(&self, s: &mut State) {
        if s.taken >= self.hub.window as usize / 2 && !s.closed {
            self.send(s, ADJUST, &[&(s.taken as u32).to_be_bytes()]);
            s.room += s.taken as i64;
            s.taken = 0;
        }
    }

    /// Ends a channel that broke the rules or whose connection is gone. What it still held is dropped: half an answer must not look like a whole one.
    fn fail(&self, s: &mut State, fault: Fault) {
        if let Some(told) = s.told.take() {
            let _ = told.send(Err(fault.clone()));
        }
        s.forget();
        s.failed.get_or_insert(fault);
        self.close(s);
        self.know(None);
    }

    // What the server says about this channel.

    /// False means that the channel is of no use and can be forgotten.
    pub fn confirmed(&self, remote: u32, credit: u32, piece: u32) -> bool {
        let s = &mut *self.state();
        if s.remote.is_some() {
            return true;
        }
        (s.remote, s.credit, s.piece) = (Some(remote), u64::from(credit), piece as usize);
        if piece == 0 {
            self.fail(s, Fault::new(Kind::Broken, "the server would not take any data"));
            return false;
        }
        if s.unwanted {
            self.close(s);
        } else if let Some(ask) = s.ask.take() {
            self.send(s, REQUEST, &[&ask]);
        } else if let Some(told) = s.told.take() {
            let _ = told.send(Ok(()));
        }
        true
    }

    pub fn refused(&self, reason: u32, words: &[u8]) {
        let words = if words.is_empty() { "open failed".into() } else { String::from_utf8_lossy(words) };
        self.fail(&mut self.state(), Fault::new(Kind::Open(reason), words));
    }

    /// The answer to what was asked for once the channel was open.
    pub fn answered(&self, yes: bool) {
        let s = &mut *self.state();
        if s.remote.is_none() || s.told.is_none() {
            return;
        }
        if !yes {
            return self.fail(s, Fault::new(Kind::Refused, format!("the server refused {}", self.what)));
        }
        if let Some(told) = s.told.take() {
            let _ = told.send(Ok(()));
        }
    }

    pub fn more_credit(&self, n: u32) {
        let s = &mut *self.state();
        s.credit = s.credit.saturating_add(u64::from(n));
        if let Some(w) = s.writer.take() {
            w.wake();
        }
    }

    /// A server that sends more than it was given room for is cut off, or it could fill memory.
    fn fits(&self, s: &mut State, n: usize) -> bool {
        if s.closed || s.remote.is_none() {
            return false;
        }
        s.room -= n as i64;
        if s.room < -SLACK {
            self.fail(s, Fault::new(Kind::Broken, "the server sent more than it was allowed to"));
            return false;
        }
        n > 0
    }

    pub fn receive(&self, data: &[u8]) {
        let s = &mut *self.state();
        if self.fits(s, data.len()) && !s.ended {
            s.keep(data);
            if let Some(w) = s.reader.take() {
                w.wake();
            }
        }
    }

    /// What a command prints as errors.
    pub fn aside(&self, data: &[u8]) {
        let s = &mut *self.state();
        if self.fits(s, data.len()) {
            if s.pieces < ERRORS {
                s.pieces += 1;
                s.errors.extend_from_slice(data);
            }
            s.taken += data.len();
            self.make_room(s);
        }
    }

    /// The server closing its side means that the connection is finished. Without this, a connection that the dev server dropped while idle
    /// looks usable, and the next request sent on it never gets an answer.
    fn end(&self, s: &mut State) {
        if s.ended || s.remote.is_none() {
            return;
        }
        s.ended = true;
        if s.size == 0 {
            self.close(s);
        } else if let Some(w) = s.reader.take() {
            w.wake();
        }
    }

    pub fn eof(&self) {
        self.end(&mut self.state());
    }

    pub fn gone(&self) {
        let s = &mut *self.state();
        s.interrupted = s.writer.is_some() && !s.closed;
        if s.told.is_some() {
            // It closed what it never opened, or never answered.
            return self.fail(s, Fault::new(Kind::Refused, format!("the server refused {}", self.what)));
        }
        self.end(s);
        self.close(s);
        self.know(None);
    }

    pub fn result(&self, code: u32) {
        self.know(Some(code));
    }

    /// The server asked for something that nobody here does.
    pub fn decline(&self) {
        self.send(&self.state(), packet::REQ_FAIL, &[]);
    }

    /// The whole connection is gone, so everything that waits on it has to fail.
    pub fn lost(&self) {
        self.fail(&mut self.state(), down());
    }

    // What our side does.

    /// Nobody wants this any more. Closing the channel alone does not end a command that prints nothing, so it is also told to stop.
    pub fn leave(&self) {
        let s = &mut *self.state();
        s.unwanted = true;
        s.told = None;
        s.forget();
        if s.remote.is_some() {
            if s.asked && !s.closed {
                let mut stop = Vec::new();
                packet::text(&mut stop, b"signal");
                stop.push(0);
                packet::text(&mut stop, b"TERM");
                self.send(s, REQUEST, &[&stop]);
            }
            self.close(s);
        }
    }
}

pub(crate) fn down() -> Fault {
    Fault::new(Kind::Down, "SSH connection lost")
}

/// A connection to a port, or what a command reads and prints. Dropping it closes it, and stops the command.
pub struct Channel(pub(crate) Arc<Line>);

impl Channel {
    /// What the command has printed as errors so far, up to 200 pieces of it.
    pub fn errors(&self) -> Vec<u8> {
        std::mem::take(&mut self.0.state().errors)
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.0.leave();
    }
}

fn error(fault: &Fault) -> io::Error {
    let kind = match fault.kind {
        Kind::Down => io::ErrorKind::ConnectionAborted,
        Kind::Broken => io::ErrorKind::InvalidData,
        _ => io::ErrorKind::ConnectionReset,
    };
    io::Error::new(kind, fault.clone())
}

fn reset(words: &str) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionReset, words)
}

impl AsyncRead for Channel {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let line = &self.0;
        let s = &mut *line.state();
        if let Some(fault) = &s.failed {
            return Poll::Ready(Err(error(fault)));
        }
        if s.size > 0 {
            s.take(buf);
            if s.ended && s.size == 0 {
                line.close(s)
            } else {
                line.make_room(s)
            }
            return Poll::Ready(Ok(()));
        }
        if s.ended || s.closed || buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        s.reader = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl AsyncWrite for Channel {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        let line = &self.0;
        let s = &mut *line.state();
        if let Some(fault) = &s.failed {
            return Poll::Ready(Err(error(fault)));
        }
        if std::mem::take(&mut s.interrupted) {
            return Poll::Ready(Err(reset("closed by server")));
        }
        let (Some(remote), false) = (s.remote, s.closed || s.finished) else { return Poll::Ready(Err(reset("channel closed"))) };
        if data.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let n = data.len().min(s.piece).min(usize::try_from(s.credit).unwrap_or(usize::MAX));
        // Two things can make it wait: the server has no room, or the control socket is behind.
        let sent = n > 0
            && line.hub.send_data(line.id, cx.waker(), |out| {
                packet::put(out, DATA, &[&remote.to_be_bytes(), &(n as u32).to_be_bytes(), &data[..n]]);
            });
        if !sent {
            s.writer = Some(cx.waker().clone());
            return Poll::Pending;
        }
        s.credit -= n as u64;
        s.writer = None;
        Poll::Ready(Ok(n))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(())) // everything written is on its way already
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let line = &self.0;
        let s = &mut *line.state();
        if !s.finished {
            s.finished = true;
            if !s.closed {
                line.send(s, EOF, &[]);
            }
        }
        Poll::Ready(Ok(()))
    }
}

/// Waits for the result of a command: its exit code, or nothing when it was cut off.
pub(crate) async fn result(line: Arc<Line>) -> Option<u32> {
    let mut news = line.result.subscribe();
    loop {
        let now = *news.borrow_and_update();
        match now {
            Ending::Known(code) => return code,
            Ending::Running => news.changed().await.ok()?,
            Ending::Closed(at) => tokio::time::timeout_at(at + LATE, news.changed()).await.ok()?.ok()?,
        }
    }
}
