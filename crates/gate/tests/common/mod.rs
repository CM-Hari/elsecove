//! A pretend machine whose apps live inside the test, and a browser that says exactly what it is told to. Nothing here leaves this computer, and the machine writes down what it was asked to dial.
#![allow(dead_code)]
use base::machine::{Fault, Kind, Later, Machine, Output, Wire};
use gate::{Asker, Event, Gate, Grants, Headers, Profile, Proxy, Resolve, Setup};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
use tokio::net::TcpStream;

/// What was sent: the first line, the headers as they were written, and the body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub first: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

fn latin(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

pub fn bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(u32::from(c)).expect("only what fits in a byte")).collect()
}

impl Message {
    /// Every value under this name.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect()
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.all(name).first().copied()
    }
    pub fn status(&self) -> u16 {
        self.first.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    /// From a whole message. An answer without a length goes on to the end.
    pub fn read(all: &str) -> Option<Message> {
        let (head, rest) = all.split_once("\r\n\r\n")?;
        let mut lines = head.split("\r\n");
        let first = lines.next()?.to_owned();
        let headers = lines.map(|l| l.split_once(':').map(|(k, v)| (k.to_owned(), v.trim().to_owned()))).collect::<Option<Vec<_>>>()?;
        let mut it = Message { first, headers, body: Vec::new() };
        it.body = if it.all("transfer-encoding").iter().any(|v| v.eq_ignore_ascii_case("chunked")) { unchunk(rest) } else { bytes(rest) };
        Some(it)
    }
}

fn unchunk(mut rest: &str) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some((size, more)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.split(';').next().unwrap_or(""), 16).unwrap_or(0);
        if n == 0 {
            break;
        }
        out.extend(bytes(&more[..more.char_indices().nth(n).map_or(more.len(), |(i, _)| i)]));
        rest = more.char_indices().nth(n + 2).map_or("", |(i, _)| &more[i..]);
    }
    out
}

/// Reads one message with its body off a connection, and leaves what comes after it.
pub async fn take<R: AsyncReadExt + Unpin>(from: &mut R, held: &mut Vec<u8>, bare: bool) -> Option<Message> {
    loop {
        if let Some(end) = held.windows(4).position(|w| w == b"\r\n\r\n") {
            let mut it = Message::read(&latin(&held[..end + 4]))?;
            let body = &held[end + 4..];
            let length = it.get("content-length").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            let chunked = it.get("transfer-encoding").is_some();
            let used = if bare {
                Some(0)
            } else if chunked {
                if body.starts_with(b"0\r\n\r\n") { Some(5) } else { body.windows(7).position(|w| w == b"\r\n0\r\n\r\n").map(|i| i + 7) }
            } else {
                (body.len() >= length).then_some(length)
            };
            if let Some(used) = used {
                it.body = if chunked { unchunk(&latin(&body[..used])) } else { body[..used].to_vec() };
                held.drain(..end + 4 + used);
                return Some(it);
            }
        }
        let mut part = vec![0; 65536];
        let n = from.read(&mut part).await.ok()?;
        if n == 0 {
            return None;
        }
        held.extend_from_slice(&part[..n]);
    }
}

type App = Arc<dyn Fn(DuplexStream, u16) -> Later<'static, ()> + Send + Sync>;

#[derive(Default)]
pub struct Pretend {
    apps: Mutex<HashMap<u16, App>>,
    faults: Mutex<HashMap<u16, Fault>>,
    names: Mutex<HashMap<String, Vec<String>>>,
    pub lost: AtomicBool,
    pub blind: AtomicBool,
    /// Everything it was asked to dial, as `host:port`.
    pub dialled: Mutex<Vec<String>>,
    /// Every request its apps saw.
    pub saw: Mutex<Vec<Message>>,
    /// Connections its apps have open.
    pub open: AtomicUsize,
}

impl Pretend {
    /// An app that gets the bare connection.
    pub fn raw<F: Future<Output = ()> + Send + 'static>(self: &Arc<Self>, port: u16, app: impl Fn(DuplexStream) -> F + Send + Sync + 'static) {
        self.apps.lock().unwrap().insert(port, Arc::new(move |wire, _| Box::pin(app(wire))));
    }
    /// An app that answers each request with the text it is given, and keeps the connection.
    pub fn app(self: &Arc<Self>, port: u16, answer: impl Fn(&Message) -> String + Send + Sync + 'static) {
        let (me, answer) = (Arc::downgrade(self), Arc::new(answer));
        self.raw(port, move |mut wire| {
            let (me, answer) = (me.clone(), answer.clone());
            async move {
                let mut held = Vec::new();
                while let Some(ask) = take(&mut wire, &mut held, false).await {
                    let text = answer(&ask);
                    if let Some(me) = me.upgrade() {
                        me.saw.lock().unwrap().push(ask);
                    }
                    if text.is_empty() || wire.write_all(&bytes(&text)).await.is_err() || text.starts_with("HTTP/1.0") {
                        return;
                    }
                }
            }
        });
    }
    /// An app that takes WebSockets and says everything back.
    pub fn echo(self: &Arc<Self>, port: u16, headers: &'static str) {
        let me = Arc::downgrade(self);
        self.raw(port, move |mut wire| {
            let me = me.clone();
            async move {
                let mut held = Vec::new();
                let Some(ask) = take(&mut wire, &mut held, false).await else { return };
                let go = ask.get("upgrade") == Some("websocket");
                if let Some(me) = me.upgrade() {
                    me.saw.lock().unwrap().push(ask);
                }
                let head = if go { format!("HTTP/1.1 101 Go\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n{headers}\r\nfirst;") } else { ok("page") };
                let _ = wire.write_all(head.as_bytes()).await;
                let _ = wire.write_all(&held).await;
                let (mut from, mut to) = tokio::io::split(wire);
                let _ = tokio::io::copy(&mut from, &mut to).await;
            }
        });
    }
    pub fn fault(&self, port: u16, kind: Kind, words: &str) {
        self.faults.lock().unwrap().insert(port, Fault::new(kind, words));
    }
    pub fn name(&self, name: &str, addresses: &[&str]) {
        self.names.lock().unwrap().insert(name.into(), addresses.iter().map(|a| (*a).to_owned()).collect());
    }
    pub fn dials(&self) -> Vec<String> {
        self.dialled.lock().unwrap().clone()
    }
    pub fn last(&self) -> Message {
        self.saw.lock().unwrap().last().cloned().unwrap_or_default()
    }
    pub fn seen(&self) -> usize {
        self.saw.lock().unwrap().len()
    }
}

struct Open(Arc<Pretend>);
impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The machine as the gate sees it.
pub struct Far(pub Arc<Pretend>);

impl Machine for Far {
    fn up(&self) -> bool {
        !self.0.lost.load(Ordering::SeqCst)
    }
    fn open<'a>(&'a self, host: &'a str, port: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async move {
            self.0.dialled.lock().unwrap().push(format!("{host}:{port}"));
            if !self.up() {
                return Err(Fault::new(Kind::Down, "SSH connection lost"));
            }
            if let Some(f) = self.0.faults.lock().unwrap().get(&port) {
                return Err(f.clone());
            }
            let app = self.0.apps.lock().unwrap().get(&port).cloned();
            let Some(app) = app else { return Err(Fault::new(Kind::Open(2), "Connection refused")) };
            let (near, far) = duplex(64 * 1024);
            self.0.open.fetch_add(1, Ordering::SeqCst);
            let open = Open(self.0.clone());
            tokio::spawn(async move {
                let _open = open;
                app(far, port).await;
            });
            Ok(Box::new(near) as Box<dyn Wire>)
        })
    }
    fn run<'a>(&'a self, _: &'a str, _: Option<&'a [u8]>, _: usize) -> Later<'a, Result<Output, Fault>> {
        Box::pin(async { Err(Fault::new(Kind::Refused, "no commands here")) })
    }
}

impl Resolve for Far {
    fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>> {
        let found = self.0.names.lock().unwrap().get(name).cloned().unwrap_or_default();
        Box::pin(async move { Ok(found) })
    }
    fn own(&self) -> Option<Arc<HashSet<IpAddr>>> {
        let own = ["127.0.0.1", "::1", "198.41.0.4", "2620::53"].iter().map(|a| a.parse().unwrap()).collect();
        (!self.0.blind.load(Ordering::SeqCst)).then(|| Arc::new(own))
    }
}

/// A gate with everything around it.
pub struct World {
    pub far: Arc<Pretend>,
    pub gate: Gate,
    pub grants: Arc<Grants>,
    pub events: Arc<Mutex<Vec<Event>>>,
}

impl World {
    pub fn new(ports: &[u16]) -> World {
        World::with(ports, |_| {})
    }
    pub fn with(ports: &[u16], change: impl FnOnce(&mut Setup)) -> World {
        let (far, grants, events) = (Arc::new(Pretend::default()), Arc::new(Grants::new(ports.iter().copied())), Arc::new(Mutex::new(Vec::new())));
        far.name("example.com", &["93.184.216.34"]);
        let machine = Arc::new(Far(far.clone()));
        let mut setup = Setup::new("THE APP", machine.clone(), machine, grants.clone());
        let hears = events.clone();
        setup.tell = Box::new(move |e| hears.lock().unwrap().push(e));
        change(&mut setup);
        World { far, gate: Gate::new(setup).unwrap(), grants, events }
    }
    pub async fn proxy(&self, profile: Profile) -> Proxy {
        Proxy::start(self.gate.clone(), profile, |_| true).await.unwrap()
    }
    /// What was reported since the last time, in short.
    pub fn told(&self) -> Vec<String> {
        let all = std::mem::take(&mut *self.events.lock().unwrap());
        all.into_iter().map(|e| format!("{:?} {} {}", e.what, e.target, e.why.unwrap_or_default()).trim_end().to_owned()).collect()
    }
}

pub fn ok(body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}", body.len())
}

pub fn headers(lines: &[(&str, &str)]) -> Headers {
    let mut h = Headers::default();
    for (k, v) in lines {
        h.push(k, *v);
    }
    h
}

pub fn dev() -> Asker {
    Asker::new(Profile::Dev)
}

/// A page's own requests, and one the person typed.
pub const OWN: &[(&str, &str)] = &[("Sec-Fetch-Site", "same-origin"), ("Sec-Fetch-Mode", "cors"), ("Sec-Fetch-Dest", "empty")];
pub const TYPED: &[(&str, &str)] = &[("Sec-Fetch-Site", "none"), ("Sec-Fetch-Mode", "navigate"), ("Sec-Fetch-Dest", "document")];
pub const LABEL: &str = "Sec-Fetch-Site: same-origin\r\n";

/// One connection to the proxy.
pub struct Client {
    pub wire: TcpStream,
    pub held: Vec<u8>,
}

impl Client {
    pub async fn new(proxy: &Proxy) -> Client {
        Client { wire: TcpStream::connect(("127.0.0.1", proxy.port())).await.unwrap(), held: Vec::new() }
    }
    pub async fn say(&mut self, text: &str) {
        let _ = self.wire.write_all(&bytes(text)).await;
    }
    pub async fn answer(&mut self) -> Option<Message> {
        within(take(&mut self.wire, &mut self.held, false)).await
    }
    pub async fn ask(&mut self, text: &str) -> Message {
        self.say(text).await;
        self.answer().await.expect("an answer")
    }
    /// Everything up to the end of the connection.
    pub async fn rest(&mut self) -> String {
        let mut all = std::mem::take(&mut self.held);
        let _ = within(self.wire.read_to_end(&mut all)).await;
        latin(&all)
    }
    /// Waits for these words in what comes next, and takes them out.
    pub async fn hears(&mut self, words: &str) {
        within(async {
            loop {
                let want = bytes(words);
                if let Some(at) = self.held.windows(want.len()).position(|w| w == want) {
                    self.held.drain(..at + want.len());
                    return;
                }
                let mut part = vec![0; 65536];
                let n = self.wire.read(&mut part).await.unwrap();
                assert!(n > 0, "it ended before {words:?}, after {:?}", latin(&self.held));
                self.held.extend_from_slice(&part[..n]);
            }
        })
        .await;
    }
}

/// Nothing in these tests takes long, so waiting longer means that something hangs.
pub async fn within<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), f).await.expect("it hangs")
}

/// Waits until it is true.
pub async fn soon(what: &str, f: impl Fn() -> bool) {
    for _ in 0..2000 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never happened: {what}");
}
