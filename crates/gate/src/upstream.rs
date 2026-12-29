//! One request on one connection to a server's app or to a website.
use crate::body::{Body, Feed, Incoming, Shape, Unsent, fault_of, write_body};
use crate::head::{Answer, Bad, Framing, REPLY_MOST, Reader, read_answer};
use crate::pool::Turn;
use crate::wires::{Busy, Line, Wired};
use base::machine::{Fault, Kind};
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, ReadHalf};
use tokio::sync::oneshot;
use tokio::time::timeout;

/// How long a connection nobody uses is kept. Most servers end it sooner.
const KEEP: Duration = Duration::from_secs(120);
/// A server that says "wait" more often than this is not going to answer.
const HINTS_MOST: usize = 50;

pub struct Sending {
    pub method: String,
    pub head: Vec<u8>,
    pub body: Body,
    pub shape: Shape,
    /// The page wants to go on with a WebSocket.
    pub socket: bool,
}

pub struct Got {
    pub answer: Answer,
    pub body: Body,
    pub socket: Option<Wired>,
}

fn told(bad: Bad) -> Fault {
    match bad {
        Bad::Closed | Bad::Cut => Fault::new(Kind::Broken, "socket hang up"),
        Bad::Broke(fault) => fault,
        Bad::TooLong => Fault::new(Kind::Broken, "Parse Error: Header overflow"),
        Bad::Odd(what) => Fault::new(Kind::Broken, format!("Parse Error: {what}")),
    }
}

/// How long the connection may rest after this answer. Servers often say when they will end it, and it is given up a little earlier.
fn keep_for(answer: &Answer) -> Option<Duration> {
    if answer.minor == 0 || answer.headers.lists("connection", "close") {
        return None;
    }
    let hint = answer.headers.text("keep-alive").and_then(|v| v.strip_prefix("timeout=")?.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok());
    match hint {
        Some(seconds) => seconds.checked_sub(1).filter(|&s| s > 0).map(|s| KEEP.min(Duration::from_secs(s))),
        None => Some(KEEP),
    }
}

/// Sends one request and comes back as soon as the answer begins. The rest of it goes on by itself, and stops when nobody wants the body any more.
pub async fn ask(line: Line, sending: Sending, turn: Option<Turn>, busy: Busy) -> Result<Got, Fault> {
    let (tell, told) = oneshot::channel();
    tokio::spawn(run(line, sending, turn, busy, tell));
    told.await.unwrap_or_else(|_| Err(Fault::new(Kind::Broken, "aborted")))
}

type Teller = oneshot::Sender<Result<Got, Fault>>;

/// How one request ended, once nothing is being written or read any more.
enum End {
    /// An answer that is still to be told, because it opens a socket or has no body.
    Bare(Answer, Teller),
    /// Everything was passed on. The connection may rest for so long, or is of no more use.
    Whole(Feed, Option<Duration>),
    Stopped,
}

async fn run(mut line: Line, sending: Sending, turn: Option<Turn>, busy: Busy, tell: Teller) {
    match exchange(&mut line, sending, tell).await {
        End::Bare(answer, tell) if answer.status == 101 => {
            let _ = tell.send(Ok(Got { answer, body: Body::empty(), socket: Some(line.whole(Some(busy))) }));
        }
        End::Bare(answer, tell) => {
            settle(line, turn, keep_for(&answer));
            drop(busy);
            let _ = tell.send(Ok(Got { answer, body: Body::empty(), socket: None }));
        }
        End::Whole(feed, keep) => {
            settle(line, turn, keep);
            drop(busy);
            feed.end().await;
        }
        End::Stopped => {}
    }
}

async fn exchange(line: &mut Line, mut sending: Sending, mut tell: Teller) -> End {
    let Line { reader, writer } = line;
    let (no_body, socket) = (sending.method == "HEAD", sending.socket);
    let mut send = pin!(async {
        let wire = |e| Unsent::Wire(fault_of(&e));
        writer.write_all(&sending.head).await.map_err(wire)?;
        writer.flush().await.map_err(wire)?;
        if sending.body.is_empty() { Ok(()) } else { write_body(writer, &mut sending.body, sending.shape).await }
    });
    let mut sent = None; // Some(false): the server stopped listening
    let first = {
        let mut read = pin!(read_first(reader, socket));
        loop {
            tokio::select! {
                _ = tell.closed() => return End::Stopped,
                r = &mut read => break r,
                r = &mut send, if sent.is_none() => match r {
                    Ok(()) => sent = Some(true),
                    Err(Unsent::Source) => return End::Stopped,
                    Err(Unsent::Wire(why)) => {
                        // It may have said why before it hung up.
                        sent = Some(false);
                        break timeout(Duration::from_secs(2), &mut read).await.ok().and_then(Result::ok).ok_or(why);
                    }
                },
            }
        }
    };
    let answer = match first {
        Ok(answer) => answer,
        Err(why) => {
            let _ = tell.send(Err(why));
            return End::Stopped;
        }
    };
    // The answer can be here before anyone looked whether everything was sent.
    if sent.is_none() {
        sent = at_once(send.as_mut()).await.map(|r| r.is_ok());
    }
    let framing = if no_body || matches!(answer.status, 101 | 204 | 304) { Framing::Length(0) } else { answer.framing };
    let mut incoming = Incoming::new(framing);
    if incoming.is_done() && (sent == Some(true) || answer.status == 101) {
        return End::Bare(answer, tell);
    }
    let keep = keep_for(&answer).filter(|_| framing != Framing::UntilClose);
    let (feed, body) = Body::parts(if let Framing::Length(n) = framing { Some(n) } else { None });
    if tell.send(Ok(Got { answer, body, socket: None })).is_err() {
        return End::Stopped;
    }
    let done = {
        let mut receive = pin!(pass_on(&mut incoming, reader, &feed));
        loop {
            tokio::select! {
                r = &mut receive => break r,
                r = &mut send, if sent.is_none() => match r {
                    Ok(()) => sent = Some(true),
                    Err(Unsent::Source) => break Err(Fault::new(Kind::Broken, "aborted")),
                    Err(Unsent::Wire(_)) => sent = Some(false),
                },
            }
        }
    };
    if sent.is_none() {
        sent = at_once(send.as_mut()).await.map(|r| r.is_ok());
    }
    match done {
        Ok(true) => End::Whole(feed, keep.filter(|_| sent == Some(true))),
        Ok(false) => End::Stopped,
        Err(why) => {
            feed.broken(why).await;
            End::Stopped
        }
    }
}

/// What it gives, if it is done already.
async fn at_once<F: Future>(mut f: Pin<&mut F>) -> Option<F::Output> {
    std::future::poll_fn(|cx| {
        Poll::Ready(match f.as_mut().poll(cx) {
            Poll::Ready(done) => Some(done),
            Poll::Pending => None,
        })
    })
    .await
}

/// The first real answer. Hints such as 100 and 103 come before it.
async fn read_first(reader: &mut Reader<ReadHalf<Wired>>, socket: bool) -> Result<Answer, Fault> {
    for _ in 0..HINTS_MOST {
        let answer = read_answer(&reader.head(REPLY_MOST).await.map_err(told)?).map_err(told)?;
        match answer.status {
            101 if socket && answer.headers.lists("upgrade", "websocket") => return Ok(answer),
            101 => return Err(Fault::new(Kind::Broken, "socket hang up")), // nobody asked for that
            100..200 => {}
            _ => return Ok(answer),
        }
    }
    Err(Fault::new(Kind::Broken, "Parse Error: only hints, and no answer"))
}

/// False: nobody wants the rest.
async fn pass_on(incoming: &mut Incoming, reader: &mut Reader<ReadHalf<Wired>>, feed: &Feed) -> Result<bool, Fault> {
    loop {
        let part = tokio::select! {
            _ = feed.unwanted() => return Ok(false),
            part = incoming.next(reader) => part?,
        };
        let Some(part) = part else { return Ok(true) };
        if feed.send(part).await.is_err() {
            return Ok(false);
        }
    }
}

/// Keeps the connection for the next request, unless there is anything odd about it.
fn settle(line: Line, turn: Option<Turn>, keep: Option<Duration>) {
    if let (Some(turn), Some(keep), true) = (turn, keep, line.reader.held().is_empty()) {
        turn.rest(line, keep);
    }
}
