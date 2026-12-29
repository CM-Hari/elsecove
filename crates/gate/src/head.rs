//! The first part of an HTTP message, read strictly. Two programs that read the same bytes differently is how requests get smuggled,
//! so anything that could be read in two ways is refused here and never passed on.
use crate::body::fault_of;
use base::machine::Fault;
use tokio::io::{AsyncRead, AsyncReadExt};

/// The most a page may send ahead of its body, cookies included.
pub const ASK_MOST: usize = 128 * 1024;
/// The most a server may answer ahead of its body.
pub const REPLY_MOST: usize = 16 * 1024;
const LINES_MOST: usize = 2000;

/// Header lines in the order and the spelling they came in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers(pub Vec<(String, Vec<u8>)>);

impl Headers {
    pub fn all<'a, 'n>(&'a self, name: &'n str) -> impl Iterator<Item = &'a [u8]> + use<'a, 'n> {
        self.0.iter().filter(move |(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_slice())
    }
    pub fn has(&self, name: &str) -> bool {
        self.all(name).next().is_some()
    }
    /// The value, if the header came exactly once.
    pub fn one<'a>(&'a self, name: &str) -> Option<&'a [u8]> {
        let mut found = self.all(name);
        let first = found.next();
        if found.next().is_some() { None } else { first }
    }
    /// Everything said under this name, joined with commas as browsers and servers do.
    pub fn text(&self, name: &str) -> Option<String> {
        let found: Vec<String> = self.all(name).map(|v| v.iter().map(|&b| char::from(b)).collect()).collect();
        (!found.is_empty()).then(|| found.join(", "))
    }
    /// Is this word in the comma-separated list?
    pub fn lists(&self, name: &str, word: &str) -> bool {
        self.text(name).is_some_and(|v| v.split(',').any(|w| w.trim().eq_ignore_ascii_case(word)))
    }
    pub fn push(&mut self, name: &str, value: impl Into<Vec<u8>>) {
        self.0.push((name.to_owned(), value.into()));
    }
    pub fn remove(&mut self, name: &str) {
        self.0.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
    }
    /// True when every line can be written out without turning into something else.
    pub fn are_clean(&self) -> bool {
        self.0.iter().all(|(k, v)| is_token(k) && v.iter().all(|&b| b == b'\t' || (b >= b' ' && b != 0x7f)))
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        for (k, v) in &self.0 {
            for part in [k.as_bytes(), b": ", v, b"\r\n"] {
                out.extend_from_slice(part);
            }
        }
    }
}

pub fn is_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// How long the body is, said in the only two ways that are not open to discussion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Length(u64),
    Chunked,
    UntilClose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub method: String,
    pub target: String,
    /// HTTP/1.0 or 1.1.
    pub minor: u8,
    pub headers: Headers,
    pub framing: Framing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub reason: String,
    pub minor: u8,
    pub headers: Headers,
    /// As the headers have it. An answer to HEAD has a length but no body.
    pub framing: Framing,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    /// The connection ended before anything came.
    Closed,
    /// It ended in the middle.
    Cut,
    Broke(Fault),
    TooLong,
    /// Not what HTTP looks like.
    Odd(&'static str),
}

/// Reads from a connection and keeps what came too early.
pub struct Reader<R> {
    pub from: R,
    held: Vec<u8>,
    at: usize,
}

impl<R: AsyncRead + Unpin> Reader<R> {
    pub fn new(from: R, held: Vec<u8>) -> Self {
        Self { from, held, at: 0 }
    }
    pub fn held(&self) -> &[u8] {
        &self.held[self.at..]
    }
    pub fn into_parts(mut self) -> (R, Vec<u8>) {
        self.held.drain(..self.at);
        (self.from, self.held)
    }
    pub fn take(&mut self, n: usize) -> Vec<u8> {
        let n = n.min(self.held.len() - self.at);
        let part = self.held[self.at..self.at + n].to_vec();
        self.skip(n);
        part
    }
    pub fn skip(&mut self, n: usize) {
        self.at = (self.at + n).min(self.held.len());
        if self.at == self.held.len() {
            self.held.clear();
            self.at = 0;
        }
    }
    /// Waits for more. Zero means that the other side is done. Nothing is lost when this is given up half-way.
    pub async fn more(&mut self) -> std::io::Result<usize> {
        if self.at > 0 {
            self.held.drain(..self.at);
            self.at = 0;
        }
        self.held.reserve(16 * 1024);
        self.from.read_buf(&mut self.held).await
    }

    /// Everything up to and including the empty line.
    pub async fn head(&mut self, most: usize) -> Result<Vec<u8>, Bad> {
        // Some clients end a body with an empty line too many.
        while self.held().len() < 2 || self.held().starts_with(b"\r\n") {
            if self.held().starts_with(b"\r\n") {
                self.skip(2);
                continue;
            }
            match self.more().await {
                Ok(0) => return Err(if self.held().is_empty() { Bad::Closed } else { Bad::Cut }),
                Err(e) => return Err(Bad::Broke(fault_of(&e))),
                Ok(_) => {}
            }
        }
        let (mut seen, mut line) = (0, 0); // line: where the current one starts
        loop {
            let held = self.held();
            while seen < held.len() {
                match held[seen] {
                    0 => return Err(Bad::Odd("a zero byte")),
                    b'\r' if held.get(seen + 1).is_some_and(|&b| b != b'\n') => return Err(Bad::Odd("a line that ends in half a line ending")),
                    b'\n' if seen == 0 || held[seen - 1] != b'\r' => return Err(Bad::Odd("a line that ends in half a line ending")),
                    b'\n' if seen - line == 1 => return if seen < most { Ok(self.take(seen + 1)) } else { Err(Bad::TooLong) },
                    b'\n' => line = seen + 1,
                    _ => {}
                }
                seen += 1;
            }
            if held.len() >= most {
                return Err(Bad::TooLong);
            }
            match self.more().await {
                Ok(0) => return Err(Bad::Cut),
                Err(e) => return Err(Bad::Broke(fault_of(&e))),
                Ok(_) => {}
            }
        }
    }
}

fn odd(e: httparse::Error) -> Bad {
    use httparse::Error::*;
    match e {
        TooManyHeaders => Bad::TooLong,
        Version => Bad::Odd("not a version of HTTP that is spoken here"),
        Status => Bad::Odd("not an HTTP status"),
        HeaderName | HeaderValue => Bad::Odd("a header with letters that may not be in it"),
        _ => Bad::Odd("not HTTP"),
    }
}

/// Room for as many header lines as there are.
fn room(head: &[u8]) -> Result<Vec<httparse::Header<'_>>, Bad> {
    let lines = head.iter().filter(|&&b| b == b'\n').count();
    if lines > LINES_MOST { Err(Bad::TooLong) } else { Ok(vec![httparse::EMPTY_HEADER; lines]) }
}

fn keep(lines: &[httparse::Header<'_>]) -> Headers {
    Headers(lines.iter().map(|h| (h.name.to_owned(), h.value.to_vec())).collect())
}

/// One length, or one "chunked", or neither. Never both, and never the same thing twice.
fn framing(headers: &Headers, minor: u8, without: Framing) -> Result<Framing, Bad> {
    let (length, coding) = (headers.has("content-length"), headers.has("transfer-encoding"));
    if length && coding {
        return Err(Bad::Odd("Content-Length can't be present with Transfer-Encoding"));
    }
    if coding {
        return match headers.one("transfer-encoding") {
            Some(v) if v.eq_ignore_ascii_case(b"chunked") && minor == 1 => Ok(Framing::Chunked),
            Some(v) if v.eq_ignore_ascii_case(b"identity") && without == Framing::UntilClose => Ok(without),
            _ => Err(Bad::Odd("a Transfer-Encoding that is not understood")),
        };
    }
    if !length {
        return Ok(without);
    }
    let digits = headers.one("content-length").filter(|v| !v.is_empty() && v.len() < 20 && v.iter().all(u8::is_ascii_digit));
    let n = digits.and_then(|v| std::str::from_utf8(v).ok()).and_then(|v| v.parse().ok());
    n.map(Framing::Length).ok_or(Bad::Odd("a Content-Length that is not one number"))
}

pub fn read_ask(head: &[u8]) -> Result<Ask, Bad> {
    let mut lines = room(head)?;
    let mut raw = httparse::Request::new(&mut lines);
    match raw.parse(head).map_err(odd)? {
        httparse::Status::Complete(n) if n == head.len() => {}
        _ => return Err(Bad::Odd("not HTTP")),
    }
    let (Some(method), Some(target), Some(minor)) = (raw.method, raw.path, raw.version) else { return Err(Bad::Odd("not HTTP")) };
    let headers = keep(raw.headers);
    if !target.is_ascii() {
        return Err(Bad::Odd("an address with letters that may not be in it"));
    }
    if headers.all("host").count() > 1 || (minor == 1 && !headers.has("host")) {
        return Err(Bad::Odd("not exactly one Host"));
    }
    let framing = framing(&headers, minor, Framing::Length(0))?;
    Ok(Ask { method: method.to_owned(), target: target.to_owned(), minor, headers, framing })
}

pub fn read_answer(head: &[u8]) -> Result<Answer, Bad> {
    let mut lines = room(head)?;
    let mut raw = httparse::Response::new(&mut lines);
    match raw.parse(head).map_err(odd)? {
        httparse::Status::Complete(n) if n == head.len() => {}
        _ => return Err(Bad::Odd("not HTTP")),
    }
    let (Some(status), Some(minor)) = (raw.code, raw.version) else { return Err(Bad::Odd("not HTTP")) };
    let headers = keep(raw.headers);
    if status < 100 {
        return Err(Bad::Odd("not an HTTP status"));
    }
    let framing = if status < 200 { Framing::Length(0) } else { framing(&headers, minor, Framing::UntilClose)? };
    Ok(Answer { status, reason: raw.reason.unwrap_or("").to_owned(), minor, headers, framing })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn head(bytes: &[u8]) -> Result<Vec<u8>, Bad> {
        Reader::new(bytes, Vec::new()).head(200).await
    }

    #[tokio::test]
    async fn only_whole_line_endings_count() {
        assert_eq!(head(b"GET / HTTP/1.1\r\nA: b\r\n\r\nrest").await.unwrap(), b"GET / HTTP/1.1\r\nA: b\r\n\r\n");
        assert_eq!(head(b"\r\n\r\nGET / HTTP/1.1\r\n\r\n").await.unwrap(), b"GET / HTTP/1.1\r\n\r\n");
        for bad in [
            &b"GET / HTTP/1.1\nA: b\n\n"[..],
            b"GET / HTTP/1.1\r\nA: b\n\r\n",
            b"GET / HTTP/1.1\r\nA: b\rC: d\r\n\r\n",
            b"\nGET / HTTP/1.1\r\n\r\n",
            b"GET /\0 HTTP/1.1\r\n\r\n",
        ] {
            assert!(matches!(head(bad).await, Err(Bad::Odd(_))), "{}", String::from_utf8_lossy(bad));
        }
        assert_eq!(head(b"").await, Err(Bad::Closed));
        assert_eq!(head(b"GET / HT").await, Err(Bad::Cut));
        assert_eq!(head(&[b'a'; 300]).await, Err(Bad::TooLong));
    }

    #[test]
    fn a_length_can_be_read_in_one_way_only() {
        let ask = |lines: &str| read_ask(format!("POST / HTTP/1.1\r\nHost: a\r\n{lines}\r\n").as_bytes()).map(|a| a.framing);
        assert_eq!(ask(""), Ok(Framing::Length(0)));
        assert_eq!(ask("Content-Length: 12\r\n"), Ok(Framing::Length(12)));
        assert_eq!(ask("Transfer-Encoding: Chunked\r\n"), Ok(Framing::Chunked));
        for bad in [
            "Content-Length: 1\r\nContent-Length: 1\r\n",
            "Content-Length: 1\r\nContent-Length: 2\r\n",
            "Content-Length: 1, 1\r\n",
            "Content-Length: +1\r\n",
            "Content-Length: -1\r\n",
            "Content-Length: 0x1\r\n",
            "Content-Length:\r\n",
            "Content-Length: 99999999999999999999\r\n",
            "Content-Length: 1\r\nTransfer-Encoding: chunked\r\n",
            "Transfer-Encoding: chunked\r\nContent-Length: 1\r\n",
            "Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n",
            "Transfer-Encoding: gzip, chunked\r\n",
            "Transfer-Encoding: chunked, identity\r\n",
            "Transfer-Encoding: identity\r\n",
            "Transfer-Encoding : chunked\r\n",
            "Transfer-Encoding: xchunked\r\n",
            " folded: x\r\n",
            "Host: b\r\n",
        ] {
            assert!(ask(bad).is_err(), "{bad:?} was accepted as {:?}", ask(bad));
        }
        assert!(read_ask(b"GET / HTTP/1.1\r\n\r\n").is_err(), "no Host");
        assert!(read_ask(b"GET / HTTP/2.0\r\nHost: a\r\n\r\n").is_err());
        assert!(read_ask(b"POST / HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n").is_err());
        assert!(read_ask(&[&b"GET / HTTP/1.1\r\nHost: a\r\n"[..], &b"a: b\r\n".repeat(2100), b"\r\n"].concat()).is_err());
    }

    #[test]
    fn answers() {
        let read = |text: &str| read_answer(text.as_bytes()).map(|a| (a.status, a.framing));
        assert_eq!(read("HTTP/1.1 200 OK\r\n\r\n"), Ok((200, Framing::UntilClose)));
        assert_eq!(read("HTTP/1.0 200\r\nTransfer-Encoding: identity\r\n\r\n"), Ok((200, Framing::UntilClose)));
        assert_eq!(read("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n"), Ok((204, Framing::Length(0))));
        for bad in [
            "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\n",
            "HTTP/1.1 20 OK\r\n\r\n",
            "HTTP/3 200 OK\r\n\r\n",
            "SSH-2.0-OpenSSH\r\n\r\n",
            "HTTP/1.1 099 No\r\n\r\n",
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }
}
