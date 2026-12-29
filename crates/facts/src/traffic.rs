//! What goes in and out. Two views of it: the requests your pages make, and every connection the machine itself has open.
//! It is kept in memory for the person to look at. Nothing is written to disk and AI tools do not get it.
mod connections;
pub use connections::{Connections, Live, Port, SERVICES, Way, connections, parse_connections};

use crate::js;
use serde::Serialize;
use std::{collections::VecDeque, fmt};
use url::Url;

const MOST: usize = 400; // requests kept
const LARGE: usize = 5_000_000; // the largest payload or response kept, in bytes
const HOLD: usize = 40_000_000; // all of them together
const FEW: usize = 200; // payloads that wait for their request, and reasons why something was stopped
/// The name of the header that marks a request the person typed. The rules own it, and it is not shown.
const PASS: &str = "x-own-pass";

pub type Headers = Vec<(String, String)>;

/// A request as the web engine tells of it, at its start and at its end.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    /// The engine's own number. The same request has it at its start and at its end.
    pub id: u64,
    /// When this happened, in milliseconds since 1970. Without it, it is now.
    pub at: Option<f64>,
    pub method: String,
    pub url: String,
    /// `mainFrame`, `subFrame`, `stylesheet`, `script`, `image`, `font`, `object`, `xhr`, `ping`, `cspReport`, `media`, `webSocket` or `other`.
    pub kind: String,
    /// The page that asks, or 0.
    pub page: u64,
    /// A script in the page told this, so it is not everything there is to know.
    pub less: bool,
}

/// How a request ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ending {
    /// 0 when there was no answer.
    pub status: u16,
    /// In the engine's words, such as `net::ERR_FAILED`, or nothing.
    pub error: String,
    pub cached: bool,
    pub headers: Headers,
    /// How many bytes came, for when the headers do not say.
    pub size: Option<f64>,
}

/// A response that was read while the person looks. `body` is the payload that was sent, if it is known.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub page: u64,
    pub url: String,
    pub method: String,
    pub body: Option<String>,
    pub at: f64,
}

/// What is inside a request. Kept apart, because it holds cookies and logins: show it only for the one request that was opened.
#[derive(Clone, PartialEq)]
pub struct Full {
    pub url: String,
    /// `web` or `dev`.
    pub profile: String,
    pub headers: Headers,
    pub body: String,
    /// Why the payload is not here: `file`, `binary`, `large`, `old`, `unseen`, or nothing.
    pub lost: &'static str,
    pub answers: Headers,
    pub reply: Option<Vec<u8>>,
    /// The length of `body` as the original counts it.
    length: usize,
}

/// Never print what is inside: it would end up in a log.
impl fmt::Debug for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Full").field("lost", &self.lost).finish_non_exhaustive()
    }
}

/// A request. As JSON it has what the list shows, and nothing of `full`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request {
    pub id: u64,
    #[serde(serialize_with = "js::write")]
    pub at: f64,
    pub method: String,
    pub url: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip)]
    pub page: u64,
    pub status: u16,
    pub error: String,
    pub why: String,
    #[serde(serialize_with = "js::write_some")]
    pub ms: Option<f64>,
    #[serde(serialize_with = "js::write_some")]
    pub size: Option<f64>,
    pub cached: bool,
    /// The person sent it with Custom cURL.
    pub mine: bool,
    /// Only what a script in the page could see is known.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub less: bool,
    #[serde(skip)]
    pub full: Full,
}

/// A line of the list. As JSON it is what the screens read as `net().list[]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row<'a> {
    #[serde(flatten)]
    pub request: &'a Request,
    /// The response was kept.
    pub got: bool,
    /// The short address, of which 300 characters are kept.
    pub shown: String,
    /// The title of the page it came from, or nothing.
    pub tab: String,
}

impl Request {
    pub fn row(&self, shown: &str, tab: &str) -> Row<'_> {
        Row { request: self, got: self.full.reply.is_some(), shown: js::cut(shown, 300), tab: tab.into() }
    }
}

/// A request that has not ended yet. It is known here even when it is no longer in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    /// The engine's number, and ours.
    pub id: u64,
    pub request: u64,
    pub page: u64,
    pub url: String,
}

/// Why the proxy refused something, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub why: String,
    pub at: f64,
}

struct Payload {
    body: String,
    lost: &'static str,
}

/// A few things in the order in which they came. A newer one with the same key takes the place of the older one.
struct Few<K, V>(VecDeque<(K, V)>);

impl<K: PartialEq, V> Few<K, V> {
    fn get(&self, key: &K) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn take(&mut self, key: &K) -> Option<V> {
        let at = self.0.iter().position(|(k, _)| k == key)?;
        self.0.remove(at).map(|(_, v)| v)
    }

    fn put(&mut self, key: K, value: V) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, old)) => *old = value,
            None => self.0.push_back((key, value)),
        }
        if self.0.len() > FEW {
            self.0.pop_front();
        }
    }
}

type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

/// The requests of one space.
pub struct Traffic {
    name: String,
    clock: Clock,
    list: VecDeque<Request>,
    rev: u64,
    next: u64,
    live: Vec<Waiting>,
    told: Few<String, Told>,
    payloads: Few<u64, Payload>,
    mine: Option<(String, String)>,
}

/// The app waking its own connection, not one of your pages.
fn own(url: &str) -> bool {
    url.starts_with("http://prime.invalid/")
}

/// A payload as text, or nothing when it is not text. A mark at its start that says so is left out.
fn text(bytes: &[u8]) -> Option<String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    std::str::from_utf8(bytes).ok().filter(|t| !t.contains('\0')).map(Into::into)
}

impl Traffic {
    /// `name` is the product's name, for the one sentence here that has it.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            clock: Box::new(js::date_now),
            list: VecDeque::new(),
            rev: 0,
            next: 1,
            live: Vec::new(),
            told: Few(VecDeque::new()),
            payloads: Few(VecDeque::new()),
            mine: None,
        }
    }

    /// With another clock, in milliseconds since 1970.
    pub fn with_clock(mut self, clock: impl Fn() -> f64 + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Goes up with every change.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// The requests that are kept, oldest first.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = &Request> + ExactSizeIterator {
        self.list.iter()
    }

    /// One request, by our own number.
    pub fn one(&self, id: u64) -> Option<&Request> {
        self.list.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.list[i])
    }

    /// The requests that have not ended yet, oldest first.
    pub fn live(&self) -> impl DoubleEndedIterator<Item = &Waiting> {
        self.live.iter()
    }

    /// Why the proxy last refused a place, written as `target` writes it.
    pub fn told(&self, target: &str) -> Option<&Told> {
        self.told.get(&target.to_owned())
    }

    /// The person is about to send this request, so the next one like it that comes from no page is theirs.
    pub fn expect(&mut self, method: impl Into<String>, url: impl Into<String>) {
        self.mine = Some((method.into(), url.into()));
    }

    /// The method and address that `expect` was told, until that request has left.
    pub fn expected(&self) -> Option<(&str, &str)> {
        self.mine.as_ref().map(|(method, url)| (method.as_str(), url.as_str()))
    }

    /// What a page is about to send. It arrives before the headers do. A part that is not bytes, such as a file, is nothing.
    pub fn payload(&mut self, id: u64, url: &str, parts: &[Option<&[u8]>]) {
        if own(url) || parts.is_empty() {
            return;
        }
        let known: Vec<&[u8]> = parts.iter().copied().flatten().collect();
        let (body, lost) = if known.len() < parts.len() {
            (None, "file")
        } else if known.iter().map(|p| p.len()).sum::<usize>() > LARGE {
            (None, "large")
        } else {
            text(&known.concat()).map_or((None, "binary"), |t| (Some(t), ""))
        };
        self.payloads.put(id, Payload { body: body.unwrap_or_default(), lost });
    }

    /// A request leaves. `profile` is `web` or `dev`.
    pub fn start(&mut self, d: &About, headers: &[(String, String)], profile: &str) {
        if own(&d.url) || !["http:", "https:", "ws:", "wss:"].iter().any(|s| d.url.starts_with(s)) {
            return;
        }
        let Payload { body, lost } = self.payloads.take(&d.id).unwrap_or(Payload { body: String::new(), lost: "" });
        let id = self.next;
        self.next += 1;
        let mine = d.page == 0 && self.mine.as_ref().is_some_and(|(method, url)| *url == d.url && *method == d.method);
        if mine {
            self.mine = None;
        }
        let length = js::length(&body);
        let headers = headers.iter().filter(|(k, _)| !k.eq_ignore_ascii_case(PASS)).cloned().collect();
        let request = Request {
            id,
            at: d.at.unwrap_or_else(&self.clock),
            method: d.method.clone(),
            url: js::cut(&d.url, 4000),
            kind: d.kind.clone(),
            page: d.page,
            status: 0,
            error: String::new(),
            why: String::new(),
            ms: None,
            size: None,
            cached: false,
            mine,
            less: d.less,
            full: Full { url: js::cut(&d.url, 64000), profile: profile.into(), headers, body, lost, answers: Vec::new(), reply: None, length },
        };
        let waiting = Waiting { id: d.id, request: id, page: d.page, url: request.url.clone() };
        match self.live.iter_mut().find(|w| w.id == d.id) {
            Some(old) => *old = waiting,
            None => self.live.push(waiting),
        }
        self.list.push_back(request);
        if self.list.len() > MOST {
            self.list.pop_front();
        }
        self.rev += 1;
        if length > 100_000 {
            self.trim();
        }
    }

    /// A request ended, was sent elsewhere, or was stopped.
    pub fn end(&mut self, d: &About, how: &Ending) {
        let place = |live: &[Waiting]| live.iter().position(|w| w.id == d.id);
        if place(&self.live).is_none() {
            self.start(d, &[], "web"); // stopped before it left, or answered from the cache
        }
        let Some(at) = place(&self.live) else { return };
        let waiting = self.live.remove(at);
        self.payloads.take(&d.id);
        self.rev += 1;
        let Ok(i) = self.list.binary_search_by_key(&waiting.request, |r| r.id) else { return }; // too long ago to be in the list
        let r = &mut self.list[i];
        r.status = how.status;
        r.error = if how.error == "net::OK" { String::new() } else { how.error.replacen("net::", "", 1) };
        r.ms = Some(js::within(0.0, js::round(d.at.unwrap_or_else(&self.clock) - r.at), f64::INFINITY));
        r.cached = how.cached;
        let size = how.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).map(|(_, v)| js::number(v));
        r.size = size.or(how.size).filter(|n| n.is_finite() && *n != 0.0);
        r.full.answers.clone_from(&how.headers);
        let told = self.told.get(&target(&r.url)).filter(|t| t.at >= r.at - 100.0 && (!r.error.is_empty() || r.status >= 400));
        if let Some(t) = told {
            r.why.clone_from(&t.why);
        } else if r.error == "ERR_BLOCKED_BY_CLIENT" {
            r.why = format!("{} stopped this: a page from the internet may not call your own apps or your home network.", self.name);
        }
    }

    fn waiting(&mut self, id: u64) -> Option<&mut Request> {
        let ours = self.live.iter().find(|w| w.id == id)?.request;
        let at = self.list.binary_search_by_key(&ours, |r| r.id).ok()?;
        self.list.get_mut(at)
    }

    /// The payload of a request that has already left, by the engine's number.
    pub fn sent(&mut self, id: u64, bytes: Option<&[u8]>) {
        let (body, lost) = match bytes {
            Some(b) if b.len() <= LARGE => text(b).map_or((String::new(), "binary"), |t| (t, "")),
            _ => (String::new(), "large"),
        };
        if let Some(r) = self.waiting(id) {
            (r.full.length, r.full.body, r.full.lost) = (js::length(&body), body, lost);
            self.rev += 1;
            self.trim();
        }
    }

    /// Why the payload of such a request is not known.
    pub fn lose(&mut self, id: u64, why: &'static str) {
        if let Some(r) = self.waiting(id) {
            r.full.lost = why;
            self.rev += 1;
        }
    }

    /// The response to a request that has not ended yet, by the engine's number.
    pub fn answer(&mut self, id: u64, bytes: Vec<u8>) {
        if bytes.len() <= LARGE
            && let Some(r) = self.waiting(id)
        {
            r.full.reply = Some(bytes);
            self.trim();
        }
    }

    /// The response a page got. Two calls can look alike and differ only in their payload, so that is compared too.
    pub fn reply(&mut self, call: &Call, bytes: Vec<u8>) {
        if bytes.len() > LARGE {
            return;
        }
        let same = |r: &&mut Request| {
            let f = &r.full;
            r.page == call.page
                && r.method == call.method
                && f.reply.is_none()
                && f.url == call.url
                && (r.at - call.at).abs() < 5000.0
                && call.body.as_ref().is_none_or(|b| !f.lost.is_empty() || f.body == *b)
        };
        if let Some(r) = self.list.iter_mut().find(same) {
            r.full.reply = Some(bytes);
            self.rev += 1;
            self.trim();
        }
    }

    /// Lets go of the oldest payloads and responses once all of them together are too much.
    fn trim(&mut self) {
        let mut n = 0;
        for f in self.list.iter_mut().rev().map(|r| &mut r.full) {
            n += f.length + f.reply.as_ref().map_or(0, Vec::len);
            if n > HOLD {
                if f.length > 0 {
                    (f.body, f.length, f.lost) = (String::new(), 0, "old");
                }
                f.reply = None;
            }
        }
    }

    /// The proxy knows why it refused something. The page only sees that it failed.
    pub fn explain(&mut self, target: impl Into<String>, why: impl Into<String>) {
        let at = (self.clock)();
        self.told.put(target.into(), Told { why: why.into(), at });
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.live.clear();
        self.payloads.0.clear();
        self.rev += 1;
    }
}

/// The place that an address leads to, as `host:port`. Nothing when it is no address.
pub fn target(url: &str) -> String {
    let Ok(u) = Url::parse(url) else { return String::new() };
    let host = u.host_str().unwrap_or_default();
    let host = host.strip_prefix('[').unwrap_or(host);
    let port = u.port().unwrap_or(if matches!(u.scheme(), "https" | "wss") { 443 } else { 80 });
    format!("{}:{port}", host.strip_suffix(']').unwrap_or(host))
}
