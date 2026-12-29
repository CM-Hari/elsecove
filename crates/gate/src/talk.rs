//! The side that faces the browser: reads HTTP/1 requests off a connection, has them carried, and writes the answers back.
use crate::body::{Body, Feed, Incoming, Shape, write_body};
use crate::gate::{Asker, Gate, MARK};
use crate::head::{ASK_MOST, Ask, Bad, Framing, Reader, read_ask};
use crate::reply::{Reply, Request, reason};
use crate::wires::{Line, Wired, join};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

/// How long a connection may wait for its next request, and how long the head of one may take once it has begun.
pub const PATIENCE: Duration = Duration::from_secs(60);
/// What may come early while an answer is on its way.
const EARLY_MOST: usize = 64 * 1024;
/// How much of a body nobody wanted is still read, so that the browser gets to see the answer.
const REST_MOST: usize = 8 << 20;

/// Waits for the first byte of whatever comes next. False: nothing came.
pub async fn begins(line: &mut Line) -> bool {
    !line.reader.held().is_empty() || matches!(timeout(PATIENCE, line.reader.more()).await, Ok(Ok(1..)))
}

/// The next request, or None when there will not be one. What cannot be read is answered here.
pub async fn next_ask(line: &mut Line, mark: &str) -> Option<Ask> {
    if !begins(line).await {
        return None;
    }
    let read = timeout(PATIENCE, line.reader.head(ASK_MOST)).await;
    let status = match read.map(|head| head.and_then(|head| read_ask(&head))) {
        Ok(Ok(ask)) => return Some(ask),
        Ok(Err(Bad::Closed | Bad::Cut | Bad::Broke(_))) => return None,
        Ok(Err(Bad::TooLong)) => 431,
        Ok(Err(Bad::Odd(_))) => 400,
        Err(_) => 408,
    };
    refuse(line, status, mark).await;
    None
}

/// An answer without a body that ends the connection.
pub async fn refuse(line: &mut Line, status: u16, mark: &str) {
    let text = format!("HTTP/1.1 {status} {}\r\n{MARK}: {mark}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n", reason(status));
    if line.writer.write_all(text.as_bytes()).await.is_err() || line.writer.shutdown().await.is_err() {
        return;
    }
    // Closing at once, with more still coming in, would throw the answer away.
    let rest = async {
        let mut n = 0;
        while let Ok(more @ 1..) = line.reader.more().await {
            n += more;
            line.reader.skip(usize::MAX);
            if n > REST_MOST {
                break;
            }
        }
    };
    let _ = timeout(Duration::from_secs(1), rest).await;
}

enum After {
    Again,
    Close,
    Socket(Wired),
}

/// Answers one request. Gives the connection back if it can be used for another.
pub async fn one(gate: &Gate, asker: &Asker, mut line: Line, ask: Ask, url: String) -> Option<Line> {
    let close = ask.minor == 0 || ["connection", "proxy-connection"].iter().any(|h| ask.headers.lists(h, "close"));
    let mut incoming = Incoming::new(ask.framing);
    let (feed, body) = match ask.framing {
        Framing::Length(0) => (None, Body::empty()),
        framing => {
            let (feed, body) = Body::parts(if let Framing::Length(n) = framing { Some(n) } else { None });
            (Some(feed), body)
        }
    };
    if feed.is_some() && ask.headers.lists("expect", "100-continue") {
        line.writer.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await.ok()?;
    }
    let (minor, no_body, begun) = (ask.minor, ask.method == "HEAD", AtomicBool::new(false));
    let request = Request { method: ask.method, url, headers: ask.headers, body };
    let after = {
        let Line { reader, writer } = &mut line;
        let answer = async {
            let reply = gate.carry(asker, request).await;
            begun.store(true, Ordering::Relaxed);
            write_reply(writer, reply, no_body, minor, close).await
        };
        tokio::select! {
            biased;
            after = answer => Some(after?),
            page = watch(reader, &mut incoming, feed) => { page?; None }
        }
    };
    match after {
        Some(After::Again) if finish(&mut line.reader, &mut incoming).await => return Some(line),
        Some(After::Socket(server)) => join(line.whole(None), server).await,
        // The page sent a body that makes no sense.
        None if !begun.load(Ordering::Relaxed) => refuse(&mut line, 400, gate.mark(asker.profile)).await,
        _ => _ = line.writer.shutdown().await,
    }
    None
}

/// Hands the request's body over as it comes in, and then keeps looking whether the page is still there. None: it is gone. Some: it broke the rules.
async fn watch<R: AsyncRead + Unpin>(from: &mut Reader<R>, incoming: &mut Incoming, feed: Option<Feed>) -> Option<()> {
    if let Some(feed) = feed {
        loop {
            match incoming.next(from).await {
                Ok(Some(part)) => {
                    if feed.send(part).await.is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    feed.end().await;
                    break;
                }
                Err(why) => {
                    let odd = why.words.starts_with("Parse Error");
                    feed.broken(why).await;
                    return odd.then_some(());
                }
            }
        }
    }
    while from.held().len() < EARLY_MOST {
        if !matches!(from.more().await, Ok(1..)) {
            return None;
        }
    }
    std::future::pending().await
}

/// Reads what is left of a body nobody wanted. False: it is too much, or it broke off.
async fn finish<R: AsyncRead + Unpin>(from: &mut Reader<R>, incoming: &mut Incoming) -> bool {
    let all = async {
        let mut n = 0;
        loop {
            match incoming.next(from).await {
                Ok(Some(part)) if n + part.len() <= REST_MOST => n += part.len(),
                end => return matches!(end, Ok(None)),
            }
        }
    };
    timeout(Duration::from_secs(10), all).await.unwrap_or(false)
}

/// None: the browser stopped reading, or the server broke off in the middle. Then the connection has to end, so that nobody takes a part for the whole.
async fn write_reply<W: AsyncWrite + Unpin>(to: &mut W, mut reply: Reply, no_body: bool, minor: u8, close: bool) -> Option<After> {
    let bare = no_body || reply.socket.is_some() || matches!(reply.status, 204 | 304);
    let shape = match reply.body.length() {
        _ if bare => None,
        Some(n) => Some(Shape::Exactly(n)),
        None if minor == 1 => Some(Shape::Chunks),
        None => Some(Shape::UntilClose),
    };
    if !bare || matches!(reply.status, 101 | 204) {
        reply.headers.remove("content-length");
    }
    match shape {
        Some(Shape::Exactly(n)) => reply.headers.push("Content-Length", n.to_string()),
        Some(Shape::Chunks) => reply.headers.push("Transfer-Encoding", "chunked"),
        _ => {}
    }
    let close = close || shape == Some(Shape::UntilClose);
    if close && reply.socket.is_none() {
        reply.headers.push("Connection", "close");
    }
    let mut head = format!("HTTP/1.1 {} {}\r\n", reply.status, reply.reason).into_bytes();
    reply.headers.write(&mut head);
    head.extend_from_slice(b"\r\n");
    to.write_all(&head).await.ok()?;
    to.flush().await.ok()?;
    if let Some(shape) = shape {
        write_body(to, &mut reply.body, shape).await.ok()?;
    }
    Some(match reply.socket {
        Some(server) => After::Socket(server),
        None if close => After::Close,
        None => After::Again,
    })
}
