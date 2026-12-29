//! Tells the app what passes, so that the person can look at it: http whole, and of what is encrypted only where it went, how much came back and how long it took.
//! Parts are copied on their way through. Nothing waits for that, and nothing larger than [`MOST`] is kept.
use crate::body::Body;
use crate::gate::Asker;
use crate::head::Headers;
use crate::permits::PASS;
use crate::policy::Profile;
use crate::reply::{Reply, Request};
use crate::sockets;
use crate::web::Address;
use crate::wires::Wired;
use base::machine::Fault;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::task::{Context, Poll, ready};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The largest body that is kept.
pub const MOST: usize = 5_000_000;

/// Gets every step as it happens. It must not take long.
pub type Record = Arc<dyn Fn(Step) + Send + Sync>;

/// What a request or an answer carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    Whole(Vec<u8>),
    /// More than is kept, or it broke off.
    Not,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Http,
    Socket,
    /// Encrypted from end to end, so nothing more than its place is known.
    Tunnel,
}

/// Times are in milliseconds since 1970. The number belongs to one request, whichever gate it passed.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Left {
        id: u64,
        at: f64,
        profile: Profile,
        way: Way,
        method: String,
        /// The address as the page meant it. For a tunnel only the host and port of it are known.
        url: String,
        headers: Headers,
    },
    /// All that it carries is on its way.
    Sent { id: u64, body: Kept },
    Ended {
        id: u64,
        at: f64,
        /// 0 when there was no answer.
        status: u16,
        headers: Headers,
        /// In the words of the engine the person knows, such as `ERR_ABORTED`, or nothing.
        error: &'static str,
        /// How many bytes came back.
        size: u64,
        body: Kept,
    },
}

/// These are about the connection to the gate, and one of them is its password.
const OURS: [&str; 5] = [PASS, "proxy-authorization", "proxy-connection", "connection", "keep-alive"];

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |t| (t.as_micros() as f64) / 1000.)
}

fn number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn seen(headers: &Headers) -> Headers {
    Headers(headers.0.iter().filter(|(k, _)| !OURS.iter().any(|o| o.eq_ignore_ascii_case(k))).cloned().collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Whole,
    /// The side that sends it stopped in the middle.
    Broken,
    /// Nobody wanted the rest.
    Dropped,
}

/// Copies a body while it passes. Its end is told once, also when nobody reads it to the end.
pub(crate) struct Tap {
    length: Option<u64>,
    size: u64,
    kept: Option<Vec<u8>>,
    over: Option<Box<dyn FnOnce(End, u64, Kept) + Send>>,
}

impl Tap {
    fn new(length: Option<u64>, over: impl FnOnce(End, u64, Kept) + Send + 'static) -> Self {
        Self { length, size: 0, kept: Some(Vec::new()), over: Some(Box::new(over)) }
    }
    pub(crate) fn part(&mut self, part: &[u8]) {
        self.size += part.len() as u64;
        match &mut self.kept {
            Some(kept) if kept.len() + part.len() <= MOST => kept.extend_from_slice(part),
            kept => *kept = None,
        }
    }
    pub(crate) fn end(&mut self, how: End) {
        if let Some(over) = self.over.take() {
            let kept = self.kept.take().filter(|_| how == End::Whole).map_or(Kept::Not, Kept::Whole);
            over(how, self.size, kept);
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // Whoever knows how long it is does not have to ask for the end.
        self.end(if self.length == Some(self.size) { End::Whole } else { End::Dropped });
    }
}

/// One request on its way. When this is dropped without an answer, the page has let go of it.
pub(crate) struct Note {
    id: u64,
    record: Record,
    worker: bool,
    over: bool,
}

impl Note {
    pub(crate) fn begin(record: Option<&Record>, asker: &Asker, request: &mut Request) -> Option<Self> {
        let record = record?.clone();
        let (id, h) = (number(), &request.headers);
        let socket = h.text("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
        let url = Address::parse(&request.url).map_or_else(
            || request.url.clone(),
            |u| {
                let host = sockets::meant(&u.host).unwrap_or_else(|| u.host.clone());
                let scheme = if socket { "ws" } else { &u.scheme }.to_owned();
                let real = Address { scheme, host, ..u };
                format!("{}://{}{}", real.scheme, real.place(), real.path)
            },
        );
        let way = if socket { Way::Socket } else { Way::Http };
        let worker = sockets::is_worker(h.text("sec-fetch-dest").as_deref());
        record(Step::Left { id, at: now(), profile: asker.profile, way, method: request.method.clone(), url, headers: seen(h) });
        if let Some(all) = request.body.held() {
            record(Step::Sent { id, body: Kept::Whole(all.to_vec()) });
        } else if !request.body.is_empty() {
            let tell = record.clone();
            // One that was refused before it was read is not known, and then there is nothing to say about it.
            let tap = Tap::new(request.body.length(), move |how, size, body| {
                if how == End::Whole || size > MOST as u64 {
                    tell(Step::Sent { id, body });
                }
            });
            request.body = std::mem::replace(&mut request.body, Body::empty()).tapped(tap);
        }
        Some(Self { id, record, worker, over: false })
    }

    pub(crate) fn failed(mut self, error: &'static str) {
        self.over = true;
        self.none(error);
    }

    fn none(&self, error: &'static str) {
        (self.record)(Step::Ended { id: self.id, at: now(), status: 0, headers: Headers::default(), error, size: 0, body: Kept::Not });
    }

    pub(crate) fn answered(mut self, method: &str, reply: &mut Reply) {
        self.over = true;
        let (id, record, status, headers, worker) = (self.id, self.record.clone(), reply.status, seen(&reply.headers), self.worker);
        let sized = reply.body.length().is_some();
        let end = move |how, size, body| {
            let error = match how {
                End::Whole => "",
                End::Dropped => "ERR_ABORTED",
                End::Broken if sized => "ERR_CONTENT_LENGTH_MISMATCH",
                End::Broken => "ERR_INCOMPLETE_CHUNKED_ENCODING",
            };
            // The gate puts lines of its own in front of a worker, so what passes here is not what the server sent.
            let body = if worker { Kept::Not } else { body };
            record(Step::Ended { id, at: now(), status, headers, error, size, body });
        };
        if method == "HEAD" || reply.socket.is_some() || matches!(status, 204 | 304) || reply.body.is_empty() {
            return end(End::Whole, 0, Kept::Whole(Vec::new()));
        }
        let tap = Tap::new(reply.body.length(), end);
        reply.body = std::mem::replace(&mut reply.body, Body::empty()).tapped(tap);
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        if !self.over {
            self.none("ERR_ABORTED");
        }
    }
}

/// An encrypted connection, or that there is none.
pub(crate) fn tunnel(record: Option<&Record>, asker: &Asker, to: &str, began: f64, got: Result<Wired, Fault>) -> Result<Wired, Fault> {
    let Some(record) = record.cloned() else { return got };
    let id = number();
    let (profile, url, headers) = (asker.profile, format!("https://{to}/"), Headers::default());
    record(Step::Left { id, at: began, profile, way: Way::Tunnel, method: "CONNECT".into(), url, headers });
    match got {
        Ok(wire) => Ok(Box::new(Counted { wire, size: 0, id, record })),
        Err(why) => {
            let headers = Headers::default();
            record(Step::Ended { id, at: now(), status: 0, headers, error: "ERR_TUNNEL_CONNECTION_FAILED", size: 0, body: Kept::Not });
            Err(why)
        }
    }
}

/// Counts what comes back.
struct Counted {
    wire: Wired,
    size: u64,
    id: u64,
    record: Record,
}

impl Drop for Counted {
    fn drop(&mut self) {
        let (id, size, headers) = (self.id, self.size, Headers::default());
        (self.record)(Step::Ended { id, at: now(), status: 0, headers, error: "", size, body: Kept::Not });
    }
}

impl AsyncRead for Counted {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, out: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let had = out.filled().len();
        let got = ready!(Pin::new(&mut self.wire).poll_read(cx, out));
        self.size += (out.filled().len() - had) as u64;
        Poll::Ready(got)
    }
}

impl AsyncWrite for Counted {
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
