//! Bodies that are passed on part by part, as they come. Nothing here waits for a whole one.
use crate::head::{Framing, Reader};
use crate::record::{End, MOST, Tap};
use base::machine::{Fault, Kind};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

const PART: usize = 64 * 1024;
/// Parts that may wait for a slow reader before the other side has to wait too.
const WAITING: usize = 4;
/// The longest line that says how long the next part is, and the longest ending after the last one.
const LINE_MOST: usize = 4 * 1024;

enum Part {
    Data(Vec<u8>),
    End,
    Broken(Fault),
}

enum From {
    Whole(Vec<u8>),
    Parts(mpsc::Receiver<Part>),
    Done,
}

/// What a request or a reply carries. Dropping it stops whoever is filling it.
pub struct Body {
    length: Option<u64>,
    /// Goes ahead of everything else.
    front: Vec<u8>,
    from: From,
    /// Sees every part that is read.
    tap: Option<Tap>,
}

/// The other end of a body: put parts in, then say that it has ended. One that is dropped before that counts as broken off, not as complete.
pub struct Feed(mpsc::Sender<Part>);

/// Nobody reads the body any more.
#[derive(Debug, PartialEq, Eq)]
pub struct Unwanted;

impl Body {
    pub fn empty() -> Body {
        Body { length: Some(0), front: Vec::new(), from: From::Done, tap: None }
    }
    pub fn whole(bytes: impl Into<Vec<u8>>) -> Body {
        let bytes = bytes.into();
        Body { length: Some(bytes.len() as u64), front: Vec::new(), from: if bytes.is_empty() { From::Done } else { From::Whole(bytes) }, tap: None }
    }
    /// With a length, exactly that many bytes have to come.
    pub fn parts(length: Option<u64>) -> (Feed, Body) {
        let (to, from) = mpsc::channel(WAITING);
        (Feed(to), Body { length, front: Vec::new(), from: From::Parts(from), tap: None })
    }
    pub fn length(&self) -> Option<u64> {
        self.length
    }
    /// All of it, if it is here already and small enough to keep a copy of.
    pub(crate) fn held(&self) -> Option<&[u8]> {
        if let From::Whole(all) = &self.from { Some(all).filter(|a| a.len() <= MOST).map(Vec::as_slice) } else { None }
    }
    pub fn is_empty(&self) -> bool {
        self.length == Some(0)
    }
    /// The next part as soon as there is one. None: it is complete. An error: it broke off, and what came so far is not all of it.
    pub async fn next(&mut self) -> Option<Result<Vec<u8>, Fault>> {
        let part = std::future::poll_fn(|cx| self.poll_next(cx)).await;
        if let Some(tap) = &mut self.tap {
            match &part {
                Some(Ok(bytes)) => tap.part(bytes),
                Some(Err(_)) => tap.end(End::Broken),
                None => tap.end(End::Whole),
            }
        }
        part
    }
    pub(crate) fn tapped(mut self, tap: Tap) -> Body {
        self.tap = Some(tap);
        self
    }
    /// Puts something in front that was not part of it.
    pub(crate) fn with_front(mut self, mut front: Vec<u8>) -> Body {
        self.length = self.length.map(|n| n + front.len() as u64);
        self.put_back(&mut front);
        self
    }
    /// Puts back what was read from it, to be read again.
    pub(crate) fn put_back(&mut self, taken: &mut Vec<u8>) {
        taken.append(&mut self.front);
        self.front = std::mem::take(taken);
    }
    fn poll_next(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Result<Vec<u8>, Fault>>> {
        if !self.front.is_empty() {
            return Some(Ok(std::mem::take(&mut self.front))).into();
        }
        let part = match &mut self.from {
            From::Done => return None.into(),
            From::Whole(_) => None,
            From::Parts(from) => Some(std::task::ready!(from.poll_recv(cx))),
        };
        let part = match part {
            Some(Some(Part::Data(d))) => return Some(Ok(d)).into(),
            Some(Some(Part::End)) => None,
            Some(Some(Part::Broken(f))) => Some(Err(f)),
            Some(None) => Some(Err(Fault::new(Kind::Broken, "aborted"))),
            None => match std::mem::replace(&mut self.from, From::Done) {
                From::Whole(all) => Some(Ok(all)),
                _ => None,
            },
        };
        self.from = From::Done;
        part.into()
    }
    /// Collects everything, up to a limit.
    pub async fn all(mut self, most: usize) -> Result<Vec<u8>, Fault> {
        let mut out = Vec::new();
        while let Some(part) = self.next().await {
            out.extend(part?);
            if out.len() > most {
                return Err(Fault::new(Kind::Other, "larger than was asked for"));
            }
        }
        Ok(out)
    }
}

impl Feed {
    pub async fn send(&self, part: Vec<u8>) -> Result<(), Unwanted> {
        if part.is_empty() { Ok(()) } else { self.put(Part::Data(part)).await }
    }
    pub async fn end(self) {
        let _ = self.put(Part::End).await;
    }
    pub async fn broken(self, why: Fault) {
        let _ = self.put(Part::Broken(why)).await;
    }
    /// Waits until nobody wants the body any more.
    pub async fn unwanted(&self) {
        self.0.closed().await;
    }
    async fn put(&self, part: Part) -> Result<(), Unwanted> {
        self.0.send(part).await.map_err(|_| Unwanted)
    }
}

fn broken(words: &str) -> Fault {
    Fault::new(Kind::Broken, words)
}

/// Takes a body off a connection.
pub struct Incoming {
    left: Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Left {
    Bytes(u64),
    /// Until the line that says how long the next part is.
    Line,
    Chunk(u64),
    /// The line ending after a part.
    Gap,
    Trailer(usize),
    UntilClose,
    Done,
}

impl Incoming {
    pub fn new(framing: Framing) -> Self {
        Self {
            left: match framing {
                Framing::Length(0) => Left::Done,
                Framing::Length(n) => Left::Bytes(n),
                Framing::Chunked => Left::Line,
                Framing::UntilClose => Left::UntilClose,
            },
        }
    }
    pub fn is_done(&self) -> bool {
        self.left == Left::Done
    }

    /// None: that was all of it. It can be given up half-way and asked again.
    pub async fn next<R: AsyncRead + Unpin>(&mut self, from: &mut Reader<R>) -> Result<Option<Vec<u8>>, Fault> {
        loop {
            match self.left {
                Left::Done => return Ok(None),
                Left::Bytes(n) | Left::Chunk(n) if !from.held().is_empty() => {
                    let part = from.take(PART.min(usize::try_from(n).unwrap_or(PART)));
                    let n = n - part.len() as u64;
                    self.left = match self.left {
                        Left::Bytes(_) if n > 0 => Left::Bytes(n),
                        Left::Bytes(_) => Left::Done,
                        _ if n > 0 => Left::Chunk(n),
                        _ => Left::Gap,
                    };
                    return Ok(Some(part));
                }
                Left::UntilClose if !from.held().is_empty() => return Ok(Some(from.take(PART))),
                Left::Gap if from.held().len() >= 2 => {
                    if !from.held().starts_with(b"\r\n") {
                        return Err(broken("Parse Error: a part that is longer than it said"));
                    }
                    from.skip(2);
                    self.left = Left::Line;
                    continue;
                }
                Left::Line | Left::Trailer(_) => {
                    if let Some(line) = line(from)? {
                        self.left = match self.left {
                            Left::Line => match size(&line)? {
                                0 => Left::Trailer(0),
                                n => Left::Chunk(n),
                            },
                            _ if line.is_empty() => Left::Done,
                            Left::Trailer(n) if n + line.len() < LINE_MOST => Left::Trailer(n + line.len() + 2), // what it says is not passed on
                            _ => return Err(broken("Parse Error: an ending that is too long")),
                        };
                        continue;
                    }
                }
                _ => {}
            }
            match from.more().await {
                Ok(0) if self.left == Left::UntilClose => {
                    self.left = Left::Done;
                    return Ok(None);
                }
                Ok(0) => return Err(broken("aborted")),
                Ok(_) => {}
                Err(e) => return Err(fault_of(&e)),
            }
        }
    }
}

/// One line without its ending, or None if it has not all come yet.
fn line<R: AsyncRead + Unpin>(from: &mut Reader<R>) -> Result<Option<Vec<u8>>, Fault> {
    let held = from.held();
    let Some(end) = held.iter().take(LINE_MOST).position(|&b| b == b'\n') else {
        return if held.len() >= LINE_MOST { Err(broken("Parse Error: a line that is too long")) } else { Ok(None) };
    };
    if end == 0 || held[end - 1] != b'\r' || held[..end - 1].contains(&b'\r') {
        return Err(broken("Parse Error: a line that ends in half a line ending"));
    }
    let line = held[..end - 1].to_vec();
    from.skip(end + 1);
    Ok(Some(line))
}

/// `1a3f` or `1a3f;something`, and nothing looser than that.
fn size(line: &[u8]) -> Result<u64, Fault> {
    let digits = line.split(|&b| b == b';').next().unwrap_or(&[]);
    let text = std::str::from_utf8(digits).ok().filter(|d| (1..=15).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_hexdigit()));
    text.and_then(|d| u64::from_str_radix(d, 16).ok()).ok_or_else(|| broken("Parse Error: Invalid character in chunk size"))
}

/// What went wrong with a connection. A machine may have put its own reason inside.
pub fn fault_of(e: &std::io::Error) -> Fault {
    match e.get_ref().and_then(|inner| inner.downcast_ref::<Fault>()) {
        Some(fault) => fault.clone(),
        None => broken(&e.to_string()),
    }
}

pub enum Unsent {
    /// The one who was sending broke off.
    Source,
    /// The connection did not take it.
    Wire(Fault),
}

/// How to write a body whose length is known, or not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Exactly(u64),
    Chunks,
    UntilClose,
}

/// Each part goes out on its own, so that a page sees it when the server sends it.
pub async fn write_body<W: AsyncWrite + Unpin>(to: &mut W, body: &mut Body, shape: Shape) -> Result<(), Unsent> {
    let wire = |e: std::io::Error| Unsent::Wire(fault_of(&e));
    let mut sent = 0u64;
    while let Some(part) = body.next().await {
        let Ok(part) = part else { return Err(Unsent::Source) };
        sent += part.len() as u64;
        match shape {
            Shape::Exactly(n) if sent > n => return Err(Unsent::Source),
            Shape::Chunks => {
                let mut framed = format!("{:x}\r\n", part.len()).into_bytes();
                framed.extend_from_slice(&part);
                framed.extend_from_slice(b"\r\n");
                to.write_all(&framed).await.map_err(wire)?;
            }
            _ => to.write_all(&part).await.map_err(wire)?,
        }
        to.flush().await.map_err(wire)?;
    }
    match shape {
        Shape::Exactly(n) if sent < n => return Err(Unsent::Source),
        Shape::Chunks => to.write_all(b"0\r\n\r\n").await.map_err(wire)?,
        _ => {}
    }
    to.flush().await.map_err(wire)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read(framing: Framing, bytes: &[u8]) -> Result<(String, String), String> {
        let (mut body, mut from, mut out) = (Incoming::new(framing), Reader::new(bytes, Vec::new()), Vec::new());
        while let Some(part) = body.next(&mut from).await.map_err(|f| f.words)? {
            out.extend(part);
        }
        Ok((String::from_utf8(out).unwrap(), String::from_utf8_lossy(from.held()).into_owned()))
    }

    #[tokio::test]
    async fn chunks_are_read_strictly() {
        let ok = |a: &str, b: &str| Ok((a.to_owned(), b.to_owned()));
        assert_eq!(read(Framing::Chunked, b"3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\nNEXT").await, ok("abcde", "NEXT"));
        assert_eq!(read(Framing::Chunked, b"0\r\nA: b\r\n\r\n").await, ok("", ""));
        assert_eq!(read(Framing::Length(3), b"abcNEXT").await, ok("abc", "NEXT"));
        assert_eq!(read(Framing::UntilClose, b"abc").await, ok("abc", ""));
        let long = [&b"0\r\n"[..], &b"A: b\r\n".repeat(2000), b"\r\n"].concat();
        for bad in [
            &b"3\r\nabcd\r\n0\r\n\r\n"[..],
            b"3\nabc\n0\n\n",
            b"0x3\r\nabc\r\n0\r\n\r\n",
            b"+3\r\nabc\r\n0\r\n\r\n",
            b"3 \r\nabc\r\n0\r\n\r\n",
            b"\r\n",
            b"fffffffffffffffff\r\n",
            b"3\r\nab",
            b"3\r\nabc\r\n",
            b"0\r\n",
            b"3\rx\r\nabc\r\n",
            &[b'1'; 5000],
            &long,
        ] {
            assert!(read(Framing::Chunked, bad).await.is_err(), "{}", String::from_utf8_lossy(&bad[..bad.len().min(40)]));
        }
        assert!(read(Framing::Length(9), b"abc").await.is_err());
    }

    #[tokio::test]
    async fn a_body_that_breaks_off_is_not_taken_for_a_whole_one() {
        let (feed, body) = Body::parts(None);
        feed.send(b"abc".to_vec()).await.unwrap();
        drop(feed);
        assert!(body.all(100).await.is_err());
        let (feed, body) = Body::parts(None);
        feed.send(b"abc".to_vec()).await.unwrap();
        feed.end().await;
        assert_eq!(body.all(100).await.unwrap(), b"abc");
        assert_eq!(Body::whole("hi").all(100).await.unwrap(), b"hi");
        let (feed, body) = Body::parts(None);
        drop(body);
        assert_eq!(feed.send(b"abc".to_vec()).await, Err(Unwanted));
        for (n, parts) in [(2, "abc"), (4, "abc")] {
            let mut out = Vec::new();
            assert!(matches!(write_body(&mut out, &mut Body::whole(parts), Shape::Exactly(n)).await, Err(Unsent::Source)));
        }
    }
}
