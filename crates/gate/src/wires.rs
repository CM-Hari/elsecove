//! Connections: counting them, reading and writing them at once, and joining two of them.
use crate::head::Reader;
use crate::policy::Place;
use base::machine::{Fault, Kind, Machine, Wire};
use std::io;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf, ReadHalf, WriteHalf};
use tokio::time::timeout;

pub type Wired = Box<dyn Wire>;

/// How many requests and tunnels are open.
#[derive(Debug, Default)]
pub struct Stats {
    active: AtomicUsize,
    peak: AtomicUsize,
}

impl Stats {
    pub fn active(&self) -> usize {
        self.active.load(Ordering::Relaxed)
    }
    /// The most there ever were at once.
    pub fn peak(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }
}

/// Counts one as open for as long as this exists.
#[derive(Debug)]
pub struct Busy(Arc<Stats>);

impl Busy {
    pub fn new(stats: &Arc<Stats>) -> Self {
        let now = stats.active.fetch_add(1, Ordering::Relaxed) + 1;
        stats.peak.fetch_max(now, Ordering::Relaxed);
        Self(stats.clone())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A connection with what was already read from it put back in front.
pub struct Rejoined {
    first: Vec<u8>,
    at: usize,
    wire: Wired,
    _busy: Option<Busy>,
}

impl Rejoined {
    pub fn wire(first: Vec<u8>, wire: Wired, busy: Option<Busy>) -> Wired {
        if first.is_empty() && busy.is_none() { wire } else { Box::new(Self { first, at: 0, wire, _busy: busy }) }
    }
}

impl AsyncRead for Rejoined {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, out: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.at < self.first.len() {
            let n = out.remaining().min(self.first.len() - self.at);
            out.put_slice(&self.first[self.at..self.at + n]);
            self.at += n;
            return Poll::Ready(Ok(()));
        }
        self.first = Vec::new();
        self.at = 0;
        Pin::new(&mut self.wire).poll_read(cx, out)
    }
}

impl AsyncWrite for Rejoined {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.wire).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.wire).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.wire).poll_shutdown(cx)
    }
}

/// A connection that can be read and written at the same time.
pub struct Line {
    pub reader: Reader<ReadHalf<Wired>>,
    pub writer: WriteHalf<Wired>,
}

impl Line {
    pub fn new(wire: Wired) -> Self {
        let (from, writer) = tokio::io::split(wire);
        Self { reader: Reader::new(from, Vec::new()), writer }
    }
    /// The connection as it was, with nothing lost.
    pub fn whole(self, busy: Option<Busy>) -> Wired {
        let (from, held) = self.reader.into_parts();
        Rejoined::wire(held, from.unsplit(self.writer), busy)
    }
}

/// Every connection is opened by the machine, never by this computer.
pub async fn dial(machine: &dyn Machine, to: &Place) -> Result<Line, Fault> {
    // Many networks have an IPv6 that leads nowhere, so an address that has others behind it gets less time.
    let mut last = None;
    for (i, host) in std::iter::once(&to.host).chain(to.or.iter().take(5)).enumerate() {
        let open = machine.open(host, to.port);
        let got = if i < to.or.len() {
            timeout(Duration::from_secs(4), open).await.unwrap_or_else(|_| Err(Fault::new(Kind::Timeout, format!("no answer from {host}"))))
        } else {
            open.await
        };
        match got {
            Ok(wire) => return Ok(Line::new(wire)),
            Err(why) => last = Some(why),
        }
    }
    Err(last.unwrap_or_else(|| Fault::new(Kind::Other, "no address")))
}

/// Carries bytes both ways until one side is done. Ends when the server has finished, even if the page never lets go.
pub async fn join(page: Wired, server: Wired) {
    let (mut from_page, mut to_page) = tokio::io::split(page);
    let (mut from_server, mut to_server) = tokio::io::split(server);
    let up = async {
        let all = copy(&mut from_page, &mut to_server).await;
        let _ = to_server.shutdown().await;
        all
    };
    let down = async {
        let all = copy(&mut from_server, &mut to_page).await;
        let _ = to_page.shutdown().await;
        all
    };
    let (mut up, mut down) = (pin!(up), pin!(down));
    tokio::select! {
        r = &mut down => if r.is_ok() { let _ = timeout(Duration::from_secs(30), up).await; },
        r = &mut up => if r.is_ok() { let _ = timeout(Duration::from_secs(300), down).await; },
    }
}

async fn copy(from: &mut ReadHalf<Wired>, to: &mut WriteHalf<Wired>) -> io::Result<()> {
    let mut part = vec![0; 32 * 1024];
    loop {
        let n = from.read(&mut part).await?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&part[..n]).await?;
        to.flush().await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::machine::{Later, Output};

    /// Its first address never answers, the second says no, the third is good.
    struct Slow;
    impl Machine for Slow {
        fn up(&self) -> bool {
            true
        }
        fn open<'a>(&'a self, host: &'a str, _: u16) -> Later<'a, Result<Wired, Fault>> {
            Box::pin(async move {
                match host {
                    "1" => std::future::pending().await,
                    "2" => Err(Fault::new(Kind::Other, "no")),
                    _ => Ok(Box::new(tokio::io::duplex(8).0) as Wired),
                }
            })
        }
        fn run<'a>(&'a self, _: &'a str, _: Option<&'a [u8]>, _: usize) -> Later<'a, Result<Output, Fault>> {
            Box::pin(async { Ok(Output::default()) })
        }
    }

    #[tokio::test]
    async fn the_next_address_is_tried() {
        let place = |all: &[&str]| Place { host: all[0].into(), port: 1, local: false, or: all[1..].iter().map(ToString::to_string).collect() };
        assert!(dial(&Slow, &place(&["1", "2", "3"])).await.is_ok());
        assert_eq!(dial(&Slow, &place(&["2"])).await.err().map(|e| e.words), Some("no".into()));
    }
}
