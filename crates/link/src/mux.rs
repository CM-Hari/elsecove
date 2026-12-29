//! Client for OpenSSH's control socket in "proxy mode" (PROTOCOL.mux, MUX_C_PROXY).
//! The system's ssh does all authentication. This only opens channels on it: connections to a port, commands, and services such as the file service.
use crate::{
    channel::{self, Channel, Line, down},
    held,
    packet::{self, Malformed, Parts},
};
use base::machine::{Fault, Kind, Later};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    task::Waker,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Notify, watch},
};

/// How much may wait for the control socket before whoever writes has to wait too.
const HIGH: usize = 65536;
/// Answers to a server that keeps asking while it takes nothing. Past this it is not a mistake.
const FLOOD: usize = 4 << 20;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How much a server may send on one channel before somebody has read it.
    pub window: u32,
    /// How long the server has to open a channel.
    pub wait: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self { window: 2 << 20, wait: Duration::from_secs(15) }
    }
}

/// What the channels and the two tasks that serve the socket share.
pub(crate) struct Hub {
    pub window: u32,
    out: Mutex<Out>,
    work: Notify,
    /// `None` once the connection is gone, so nothing can be added to it any more.
    lines: Mutex<Option<Lines>>,
    gone: watch::Sender<bool>,
}

#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    /// Channels that wait for the socket, by number, so that each is in here once.
    behind: HashMap<u32, Waker>,
    closed: bool,
}

#[derive(Default)]
struct Lines {
    all: HashMap<u32, Arc<Line>>,
    next: u32,
}

impl Hub {
    /// Small messages always go, or a busy socket would keep the server from getting room to send.
    pub fn send(&self, fill: impl FnOnce(&mut Vec<u8>)) {
        let mut out = held(&self.out);
        if !out.closed {
            fill(&mut out.bytes);
            drop(out);
            self.work.notify_one();
        }
    }

    /// Data goes only when the socket keeps up. False means: wait, and the waker is called when there is a point in trying again.
    pub fn send_data(&self, id: u32, waker: &Waker, fill: impl FnOnce(&mut Vec<u8>)) -> bool {
        let mut out = held(&self.out);
        if out.closed {
            return false;
        }
        if out.bytes.len() >= HIGH {
            out.behind.insert(id, waker.clone());
            return false;
        }
        fill(&mut out.bytes);
        drop(out);
        self.work.notify_one();
        true
    }

    /// Everything that waits on this connection has to fail when the connection does, also what never got an answer.
    fn shut(&self) {
        let Some(lines) = held(&self.lines).take() else { return };
        *held(&self.out) = Out { closed: true, ..Out::default() };
        for line in lines.all.values() {
            line.lost();
        }
        self.gone.send_replace(true);
    }

    fn line(&self, id: u32) -> Option<Arc<Line>> {
        held(&self.lines).as_ref()?.all.get(&id).cloned()
    }

    fn forget(&self, id: u32) {
        if let Some(lines) = &mut *held(&self.lines) {
            lines.all.remove(&id);
        }
    }

    /// One message from the server. An error means that it was cut short or made up.
    fn take(&self, message: &[u8]) -> Result<(), Malformed> {
        let mut p = Parts(message);
        p.byte()?;
        let kind = p.byte()?;
        if !(packet::CONFIRM..=packet::REQ_FAIL).contains(&kind) {
            return Ok(());
        }
        let Some(line) = self.line(p.number()?) else { return Ok(()) };
        match kind {
            packet::CONFIRM => {
                if !line.confirmed(p.number()?, p.number()?, p.number()?) {
                    self.forget(line.id);
                }
            }
            packet::OPEN_FAIL => {
                line.refused(p.number()?, p.text()?);
                self.forget(line.id);
            }
            packet::ADJUST => line.more_credit(p.number()?),
            packet::DATA => {
                let data = p.text()?;
                p.end()?;
                line.receive(data);
            }
            packet::MORE => {
                p.number()?;
                let data = p.text()?;
                p.end()?;
                line.aside(data);
            }
            packet::EOF => line.eof(),
            packet::CLOSE => {
                self.forget(line.id);
                line.gone();
            }
            packet::REQUEST => {
                let (what, answer) = (p.text()?, p.byte()? != 0);
                if what == b"exit-status" {
                    line.result(p.number()?);
                }
                if answer {
                    if held(&self.out).bytes.len() > FLOOD {
                        return Err(Malformed);
                    }
                    line.decline();
                }
            }
            yes => line.answered(yes == packet::REQ_OK),
        }
        Ok(())
    }
}

/// Reads whole packets from the socket. One buffer is used again and again, and it grows only for a packet that does not fit.
struct Incoming {
    socket: OwnedReadHalf,
    buf: Vec<u8>,
    from: usize,
    to: usize,
}

impl Incoming {
    /// Gets more from the socket. False means that it is closed.
    async fn fill(&mut self) -> bool {
        if self.from > 0 {
            self.buf.copy_within(self.from..self.to, 0);
            (self.from, self.to) = (0, self.to - self.from);
        }
        if self.to == self.buf.len() {
            self.buf.resize(self.to * 2, 0);
        }
        match self.socket.read(&mut self.buf[self.to..]).await {
            Ok(n) => {
                self.to += n;
                n > 0
            }
            Err(_) => false,
        }
    }

    /// Where the next whole packet is, if it has arrived.
    fn next(&mut self) -> Result<Option<&[u8]>, Malformed> {
        let Some(p) = packet::first(&self.buf[self.from..self.to])? else { return Ok(None) };
        self.from += p.len() + 4;
        Ok(Some(p))
    }

    async fn agree(&mut self) -> Result<(), Fault> {
        loop {
            while let Some(p) = self.next().map_err(|_| down())? {
                match Parts(p).number().map_err(|_| down())? {
                    packet::HELLO => {}
                    packet::PROXY => return Ok(()),
                    other => return Err(Fault::new(Kind::Broken, format!("unexpected control-socket reply 0x{other:x}"))),
                }
            }
            if !self.fill().await {
                return Err(down());
            }
        }
    }
}

async fn read(mut incoming: Incoming, hub: Arc<Hub>) {
    let mut gone = hub.gone.subscribe();
    loop {
        loop {
            match incoming.next() {
                Ok(Some(p)) if hub.take(p).is_ok() => {}
                Ok(None) => break,
                _ => return hub.shut(), // cut short or made up: end this connection, not the whole app
            }
        }
        let more = tokio::select! { more = incoming.fill() => more, _ = gone.wait_for(|g| *g) => false };
        if !more {
            return hub.shut();
        }
    }
}

async fn write(mut socket: OwnedWriteHalf, hub: Arc<Hub>) {
    let mut gone = hub.gone.subscribe();
    let mut bytes = Vec::new();
    loop {
        let behind = {
            let mut out = held(&hub.out);
            std::mem::swap(&mut out.bytes, &mut bytes);
            std::mem::take(&mut out.behind)
        };
        behind.into_values().for_each(Waker::wake);
        let sent = async {
            if bytes.is_empty() {
                hub.work.notified().await;
                return true;
            }
            socket.write_all(&bytes).await.is_ok()
        };
        let sent = tokio::select! { sent = sent => sent, _ = gone.wait_for(|g| *g) => false };
        if !sent {
            return hub.shut();
        }
        bytes.clear();
        bytes.shrink_to(HIGH * 4);
    }
}

/// One login's control socket. Dropping it ends every channel on it.
pub struct Mux {
    hub: Arc<Hub>,
    wait: Duration,
}

/// A command or a service of the server that is running.
pub struct Session {
    /// Carries what it prints, and what it is given to read.
    pub channel: Channel,
    pub ended: Later<'static, Option<u32>>,
}

impl Mux {
    pub async fn connect(path: &Path) -> Result<Self, Fault> {
        Self::connect_with(path, Limits::default()).await
    }

    pub async fn connect_with(path: &Path, limits: Limits) -> Result<Self, Fault> {
        let (from, mut to) = UnixStream::connect(path).await.map_err(|_| down())?.into_split();
        to.write_all(&packet::greeting()).await.map_err(|_| down())?;
        let mut incoming = Incoming { socket: from, buf: vec![0; 128 << 10], from: 0, to: 0 };
        incoming.agree().await?;
        let hub = Arc::new(Hub {
            window: limits.window,
            out: Mutex::default(),
            work: Notify::new(),
            lines: Mutex::new(Some(Lines::default())),
            gone: watch::Sender::new(false),
        });
        tokio::spawn(read(incoming, hub.clone()));
        tokio::spawn(write(to, hub.clone()));
        Ok(Self { hub, wait: limits.wait })
    }

    pub fn closed(&self) -> bool {
        *self.hub.gone.borrow()
    }

    /// How many channels there are, also those that are still being opened or closed.
    pub fn count(&self) -> usize {
        held(&self.hub.lines).as_ref().map_or(0, |l| l.all.len())
    }

    /// Resolves when the connection is gone.
    pub fn gone(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut gone = self.hub.gone.subscribe();
        async move {
            let _ = gone.wait_for(|g| *g).await;
        }
    }

    pub fn close(&self) {
        self.hub.shut();
    }

    /// Connects to a port as seen from the server.
    pub async fn open(&self, host: &str, port: u16) -> Result<Channel, Fault> {
        let mut to = Vec::new();
        packet::text(&mut to, host.as_bytes());
        to.extend_from_slice(&u32::from(port).to_be_bytes());
        packet::text(&mut to, b"127.0.0.1");
        to.extend_from_slice(&0u32.to_be_bytes());
        self.channel("direct-tcpip", &to, format!("{host}:{port}"), None).await
    }

    pub async fn exec(&self, command: impl AsRef<[u8]>) -> Result<Session, Fault> {
        self.session("exec", command.as_ref(), "the command".into()).await
    }

    /// A service that the server offers by name, such as "sftp".
    pub async fn subsystem(&self, name: &str) -> Result<Session, Fault> {
        self.session("subsystem", name.as_bytes(), format!("its {name} service")).await
    }

    async fn session(&self, kind: &str, value: &[u8], what: String) -> Result<Session, Fault> {
        let mut ask = Vec::new();
        packet::text(&mut ask, kind.as_bytes());
        ask.push(1);
        packet::text(&mut ask, value);
        let channel = self.channel("session", &[], what, Some(ask)).await?;
        let ended = Box::pin(channel::result(channel.0.clone()));
        Ok(Session { channel, ended })
    }

    /// One channel. `ask` is what to send once it is open, and its answer decides whether the channel is of any use.
    async fn channel(&self, kind: &str, extra: &[u8], what: String, ask: Option<Vec<u8>>) -> Result<Channel, Fault> {
        let late = Fault::new(Kind::Timeout, format!("no answer from {what}"));
        let (line, answer) = {
            let mut lines = held(&self.hub.lines);
            let lines = lines.as_mut().ok_or_else(down)?;
            while lines.all.contains_key(&lines.next) {
                lines.next = lines.next.wrapping_add(1);
            }
            let (line, answer) = Line::new(lines.next, what, self.hub.clone(), ask);
            lines.all.insert(line.id, line.clone());
            lines.next = lines.next.wrapping_add(1);
            (line, answer)
        };
        // From here on, dropping the channel closes it, or refuses it when the server's answer comes too late.
        let channel = Channel(line);
        self.hub.send(|out| {
            let mut name = Vec::new();
            packet::text(&mut name, kind.as_bytes());
            let numbers = [channel.0.id, self.hub.window, 32768].map(u32::to_be_bytes);
            packet::put(out, packet::OPEN, &[&name, numbers.as_flattened(), extra]);
        });
        match tokio::time::timeout(self.wait, answer).await {
            Ok(Ok(answer)) => answer.map(|()| channel),
            Ok(Err(_)) => Err(down()),
            Err(_) => Err(late),
        }
    }
}

impl Drop for Mux {
    fn drop(&mut self) {
        self.close();
    }
}
