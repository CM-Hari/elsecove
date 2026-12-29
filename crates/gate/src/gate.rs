//! The rules, applied to one request at a time. The proxy and the app both come through here, so there is one place where a page is let through or not.
use crate::body::{Body, Shape};
use crate::head::{Headers, is_token};
use crate::home::{Home, Says};
use crate::permits::{Grants, PASS, Pass, Passes};
use crate::policy::{Facts, Place, Profile, Resolve, both_agree, decide};
use crate::pool::{Key, Pool};
use crate::record::{self, Note, Record};
use crate::reply::{NOBODY, Reply, Request, failed};
use crate::secret::word;
use crate::sockets::{self, ask_plainly, dress, is_worker, keep_apart};
use crate::upstream::{Sending, ask};
use crate::web::Address;
use crate::wires::{Busy, Stats, Wired, dial};
use base::machine::{Fault, Kind, Later, Machine};
use std::sync::Arc;

/// Every answer that came through the gate has this header, with a value that is new for each run and each profile. See [`Gate::mark`].
pub const MARK: &str = "x-own-mark";

/// These belong to one connection and not to the message, so they are not passed on. Nor are our own.
const HOP: [&str; 11] =
    [MARK, PASS, "connection", "keep-alive", "proxy-authorization", "proxy-connection", "proxy-authenticate", "te", "trailer", "transfer-encoding", "upgrade"];

/// Who wants something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asker {
    pub profile: Profile,
    /// The origin of the page that asks, when the caller knows it, such as `https://example.com`. It is a second check beside the request's own headers:
    /// if the two disagree, the request is refused. Leave it out for an address the person typed, because no page asks for that.
    pub origin: Option<String>,
}

impl Asker {
    pub fn new(profile: Profile) -> Self {
        Self { profile, origin: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A request went on its way.
    Http,
    /// A connection was opened whose contents are not looked at: a WebSocket, or an encrypted one.
    Tunnel,
    Blocked,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub what: What,
    pub profile: Profile,
    /// `host:port`, as the page meant it.
    pub target: String,
    pub why: Option<String>,
    /// Set when allowing this port would help.
    pub port: Option<u16>,
}

type Tell = Box<dyn Fn(Event) + Send + Sync>;
type Cookies = Box<dyn Fn(Asker, String) -> Later<'static, Option<String>> + Send + Sync>;
type SetCookies = Box<dyn Fn(Asker, String, Vec<String>) + Send + Sync>;

/// What the gate needs from the app.
pub struct Setup {
    /// The product's name, for one message.
    pub app: String,
    pub machine: Arc<dyn Machine>,
    pub names: Arc<dyn Resolve>,
    pub grants: Arc<Grants>,
    /// Hears about everything that is let through or refused. It must not take long.
    pub tell: Tell,
    /// The engine does not send localhost's cookies to a WebSocket's other name, so the app has to say what they are.
    /// It gets the real address, written as `http://localhost:3000/live` because that is how cookies are kept, and answers with the value of the Cookie header.
    pub cookies: Cookies,
    /// The Set-Cookie headers of the answer to such a WebSocket, for the same address. The page does not get them.
    pub set_cookies: SetCookies,
    /// Gets a copy of everything that passes, for the person to look at.
    pub record: Option<Record>,
    /// The most requests to one address at once, for each profile.
    pub most: usize,
    /// For the pages of your own spaces: other rules, and localhost is this computer. See `home.rs`.
    pub home: Option<Arc<Home>>,
    /// What [`Gate::mark`] says, dev first, when it has to be the same in every run: pages that the engine kept on disk still carry it.
    pub marks: Option<[String; 2]>,
}

impl Setup {
    pub fn new(app: impl Into<String>, machine: Arc<dyn Machine>, names: Arc<dyn Resolve>, grants: Arc<Grants>) -> Self {
        let (cookies, set_cookies): (Cookies, SetCookies) = (Box::new(|_, _| Box::pin(async { None })), Box::new(|_, _, _| {}));
        Self { app: app.into(), machine, names, grants, tell: Box::new(|_| {}), cookies, set_cookies, record: None, most: 100, home: None, marks: None }
    }
}

struct Inner {
    setup: Setup,
    dev: String,
    web: String,
    passes: Arc<Passes>,
    pool: Pool,
    stats: Arc<Stats>,
}

/// Copies of a gate are the same gate.
#[derive(Clone)]
pub struct Gate(Arc<Inner>);

/// Where a request is meant to go, before anyone has asked whether it may.
struct Meant {
    host: String,
    port: u16,
    /// It is a WebSocket that a page's script gave another name.
    renamed: bool,
}

impl Meant {
    fn shown(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

const ASKED: &str = "the person is asked";

fn blocked(why: &str) -> Fault {
    Fault::new(Kind::Blocked(None), why)
}

impl Gate {
    pub fn new(mut setup: Setup) -> Result<Gate, Fault> {
        let pool = Pool::new(setup.most.max(1));
        let [dev, web] = match setup.marks.take() {
            Some(marks) => marks,
            None => [word()?, word()?],
        };
        Ok(Gate(Arc::new(Inner { setup, dev, web, passes: Arc::default(), pool, stats: Arc::default() })))
    }

    /// What the [`MARK`] header of every answer for this profile says. A page of localhost without it did not come from the server, but from this computer, and must not be shown.
    pub fn mark(&self, profile: Profile) -> &str {
        match profile {
            Profile::Dev => &self.0.dev,
            Profile::Web => &self.0.web,
        }
    }

    /// For one request the person typed, to one port. `sealed`: it is encrypted and cannot carry the pass, so the next connection to that port counts instead.
    pub fn pass(&self, port: u16, sealed: bool) -> Result<Pass, Fault> {
        self.0.passes.give(port, sealed)
    }

    pub fn stats(&self) -> &Stats {
        &self.0.stats
    }

    /// The only place where a host name becomes what it stands for.
    fn meant(&self, host: &str, port: u16) -> Meant {
        // Your own spaces need no other names: there localhost is this computer anyway.
        let real = if self.0.setup.home.is_some() { None } else { sockets::meant(host) };
        Meant { renamed: real.is_some(), host: real.unwrap_or_else(|| host.into()), port }
    }

    /// The only place where that becomes an address to dial. `mine`: the person asked for this one, so the port need not be allowed.
    async fn destination(&self, profile: Profile, to: &Meant, mine: bool) -> Result<Place, Fault> {
        let Setup { grants, names, app, .. } = &self.0.setup;
        decide(profile, &to.host, to.port, |p| (mine && p == to.port) || grants.has(p), names.as_ref(), app).await
    }

    /// Who opens the connection to that place.
    fn machine(&self, place: &Place) -> Arc<dyn Machine> {
        let Setup { machine, home, .. } = &self.0.setup;
        home.as_ref().map_or_else(|| machine.clone(), |h| h.machine(place, machine))
    }

    /// Lets go of the connections that are kept for later.
    pub fn forget(&self) {
        self.0.pool.clear();
    }

    /// The words of the original for a page that goes too close to home.
    fn too_close(&self) -> Fault {
        blocked(&format!("{} stopped this: a page from the internet may not call your own apps or your home network.", self.0.setup.app))
    }

    fn report(&self, what: What, profile: Profile, to: &Meant, why: Option<&Fault>) {
        let port = why.and_then(|f| if let Kind::Blocked(port) = f.kind { port } else { None });
        (self.0.setup.tell)(Event { what, profile, target: to.shown(), why: why.map(|f| f.words.clone()), port });
    }

    fn refuse(&self, profile: Profile, to: &Meant, why: &Fault) {
        self.report(if matches!(why.kind, Kind::Blocked(_)) { What::Blocked } else { What::Failed }, profile, to, Some(why));
    }

    /// Carries one `http://` request to where it wants to go, if it may. It always answers: when something is wrong, with a page that says what.
    /// The body comes part by part as the server sends it. Dropping the reply, or this call, stops everything behind it.
    pub async fn carry(&self, asker: &Asker, mut request: Request) -> Reply {
        let (note, method) = (Note::begin(self.record(), asker, &mut request), request.method.clone());
        let mut reply = self.answer(asker, request).await;
        if let Some(note) = note {
            note.answered(&method, &mut reply);
        }
        reply.headers.remove(MARK);
        reply.headers.push(MARK, self.mark(asker.profile));
        reply
    }

    async fn answer(&self, asker: &Asker, mut request: Request) -> Reply {
        let socket = wants_socket(&request);
        let url = Address::parse(&request.url).filter(|u| u.scheme == "http" || (u.scheme == "ws" && socket));
        let odd = !is_token(&request.method) || request.method == "CONNECT" || !request.headers.are_clean() || request.headers.all("host").count() > 1;
        let Some(url) = url.filter(|_| !odd) else { return Reply::new(400, Body::empty()) };
        let to = self.meant(&url.host, url.port_or_usual());
        let real = Address { scheme: "http".into(), host: to.host.clone(), ..url };
        let facts = Facts::of(&request.method, &request.headers);
        // The engine says what a request is for only on its way to localhost. Elsewhere a page is what asks for text/html first.
        let page = facts.dest.as_deref().map_or_else(|| request.headers.text("accept").is_some_and(|a| a.starts_with("text/html,")), |d| d == "document");
        let (page, worker) = (page, is_worker(facts.dest.as_deref()));
        let own = self.0.setup.home.as_deref();
        let may = match own {
            Some(home) => self.at_home(home, asker, &facts, &real, socket).await.map(|(place, near)| (place, near == 1)),
            None => self.may(asker, &facts, &to, socket, &request.headers).await.map(|place| (place, false)),
        };
        let (page, worker) = (page, worker && own.is_none());
        let (place, around) = match may {
            Ok(place) => place,
            // The page that sent the tab away stays, with the question above it.
            Err(why) if why.words == ASKED => return Reply::new(204, Body::empty()),
            Err(why) => {
                self.refuse(asker.profile, &to, &why);
                return failed(&why, page);
            }
        };
        let busy = Busy::new(&self.0.stats);
        self.report(if socket { What::Tunnel } else { What::Http }, asker.profile, &to, None);
        // Whoever keeps the cookies may want to know which page this is for.
        let whose = Asker { profile: asker.profile, origin: asker.origin.clone().or(facts.origin) };
        let address = format!("http://{}{}", real.place(), real.path);
        if to.renamed {
            request.headers.remove("host");
            // The engine keeps the cookies of the other name apart from localhost's, so whatever it sent is not what the page has.
            request.headers.remove("cookie");
            if let Some(cookies) = (self.0.setup.cookies)(whose.clone(), address.clone()).await.filter(|c| is_clean(c)) {
                request.headers.push("Cookie", cookies);
            }
        }
        if worker {
            ask_plainly(&mut request.headers);
        }
        let got = match self.send(asker.profile, &place, outgoing(request, &real, socket), busy).await {
            Ok(reply) if worker => dress(reply).await,
            got => got,
        };
        match got {
            Ok(mut reply) => {
                if around {
                    says_who_asks(&mut reply.headers);
                }
                if own.is_none() {
                    keep_apart(&mut reply.headers);
                }
                if to.renamed {
                    let set: Vec<String> = reply.headers.all("set-cookie").map(|v| String::from_utf8_lossy(v).into_owned()).collect();
                    reply.headers.remove("set-cookie");
                    if !set.is_empty() {
                        (self.0.setup.set_cookies)(whose, address, set);
                    }
                }
                reply
            }
            Err(why) => {
                let why = self.explain(why, &place);
                self.refuse(asker.profile, &to, &why);
                failed(&why, page)
            }
        }
    }

    async fn may(&self, asker: &Asker, facts: &Facts, to: &Meant, socket: bool, headers: &Headers) -> Result<Place, Fault> {
        if to.renamed && !socket {
            return Err(blocked("this name is only for WebSockets"));
        }
        let mine = !to.renamed && self.0.passes.fits(headers, to.port);
        let place = self.destination(asker.profile, to, mine).await?;
        // Under the other name the remaining labels say how the page and that name are related, which is not the question. The Origin is the page's own, and has to be there.
        let facts = if to.renamed { &Facts { origin: facts.origin.clone(), ..Facts::default() } } else { facts };
        if place.local && !mine && !both_agree(facts, asker.origin.as_deref()) {
            return Err(blocked(if socket {
                "a public page tried to open a socket to your dev server"
            } else {
                "a public page tried to call your dev server"
            }));
        }
        Ok(place)
    }

    /// The same for a page of your own spaces, and how close to home that is.
    async fn at_home(&self, home: &Home, asker: &Asker, facts: &Facts, to: &Address, socket: bool) -> Result<(Place, u8), Fault> {
        let Setup { app, grants, .. } = &self.0.setup;
        let (place, near) = home.place(&to.host, to.port_or_usual(), app).await?;
        // The engine names what it asked for, and a WebSocket is asked for as http here.
        match home.may(asker.profile, to, facts, socket, near, grants).await {
            Says::Yes => Ok((place, near)),
            Says::No => Err(self.too_close()),
            Says::Asked => Err(Fault::new(Kind::Blocked(None), ASKED)),
        }
    }

    async fn send(&self, profile: Profile, place: &Place, sending: Sending, busy: Busy) -> Result<Reply, Fault> {
        let machine = self.machine(place);
        let machine = machine.as_ref();
        let got = if sending.socket {
            ask(dial(machine, place).await?, sending, None, busy).await?
        } else {
            let key = Key { profile, host: place.host.clone(), port: place.port };
            let turn = self.0.pool.turn(&key).await;
            let again = (sending.body.is_empty() && matches!(sending.method.as_str(), "GET" | "HEAD")).then(|| Sending {
                method: sending.method.clone(),
                head: sending.head.clone(),
                body: Body::empty(),
                ..sending
            });
            match (turn.rested().await, again) {
                // A connection the server had already dropped: safe to repeat a request without a body.
                (Some(line), Some(again)) => match ask(line, sending, Some(turn), busy).await {
                    Ok(got) => got,
                    Err(_) => {
                        let turn = self.0.pool.turn(&key).await;
                        ask(dial(machine, place).await?, again, Some(turn), Busy::new(&self.0.stats)).await?
                    }
                },
                (Some(line), None) => ask(line, sending, Some(turn), busy).await?,
                (None, _) => ask(dial(machine, place).await?, sending, Some(turn), busy).await?,
            }
        };
        let mut reply = Reply { status: got.answer.status, reason: got.answer.reason, headers: got.answer.headers, body: got.body, socket: got.socket };
        reply.headers.0.retain(|(k, _)| !is_hop(k));
        if reply.socket.is_some() {
            reply.headers.push("Upgrade", "websocket");
            reply.headers.push("Connection", "Upgrade");
        }
        Ok(reply)
    }

    /// Puts the reason in the words a person can act on.
    fn explain(&self, why: Fault, place: &Place) -> Fault {
        if !self.machine(place).up() {
            return Fault::new(Kind::Down, "SSH connection lost");
        }
        let whose = if self.0.setup.home.is_some() { "" } else { " on the server" };
        let nobody = why.kind == Kind::Open(NOBODY) || why.words.to_lowercase().contains("refused");
        match why.kind {
            Kind::Down => why,
            _ if nobody && place.local => Fault::new(
                Kind::Open(NOBODY),
                format!("Nothing is running on port {}{whose}. Start your app{}.", place.port, if whose.is_empty() { "" } else { " there" }),
            ),
            Kind::Open(_) => Fault::new(Kind::Other, why.words),
            _ => why,
        }
    }

    /// Opens a connection whose contents stay closed to us, such as an encrypted one. The page that asks cannot be seen here, so the engine's side has to check that.
    pub async fn tunnel(&self, asker: &Asker, host: &str, port: u16) -> Result<Wired, Fault> {
        let began = record::now();
        let got = self.wire(asker, host, port).await;
        record::tunnel(self.record(), asker, &self.meant(host, port).shown(), began, got)
    }

    pub(crate) fn busy(&self) -> Busy {
        Busy::new(&self.0.stats)
    }

    pub(crate) fn record(&self) -> Option<&Record> {
        self.0.setup.record.as_ref()
    }

    /// To wherever the person says, by the way that websites take now.
    pub(crate) async fn wire_own(&self, host: &str, port: u16) -> Result<Wired, Fault> {
        let Some(home) = &self.0.setup.home else { return Err(blocked("only your own spaces have no rules for what you write yourself")) };
        let (place, _) = home.place(host, port, &self.0.setup.app).await?;
        let line = dial(self.machine(&place).as_ref(), &place).await.map_err(|why| self.explain(why, &place))?;
        Ok(line.whole(Some(Busy::new(&self.0.stats))))
    }

    pub(crate) async fn wire(&self, asker: &Asker, host: &str, port: u16) -> Result<Wired, Fault> {
        let to = self.meant(host, port);
        let open = async {
            if to.renamed {
                return Err(blocked("this name is only for WebSockets that are not encrypted"));
            }
            let local = crate::address::is_loopback_host(&to.host);
            let mine = local && !self.0.setup.grants.has(port) && self.0.passes.use_sealed(port);
            let place = match &self.0.setup.home {
                Some(home) => {
                    let (place, near) = home.place(&to.host, port, &self.0.setup.app).await?;
                    if !home.may_open(asker.profile, &to.host, port, near, &self.0.setup.grants).await {
                        return Err(self.too_close());
                    }
                    place
                }
                None => self.destination(asker.profile, &to, mine).await?,
            };
            let machine = self.machine(&place);
            let line = dial(machine.as_ref(), &place).await;
            line.map_err(|why| if machine.up() { why } else { Fault::new(Kind::Down, "SSH connection lost") })
        };
        match open.await {
            Ok(line) => {
                self.report(What::Tunnel, asker.profile, &to, None);
                Ok(line.whole(Some(Busy::new(&self.0.stats))))
            }
            Err(why) => {
                self.refuse(asker.profile, &to, &why);
                Err(why)
            }
        }
    }

    /// Is this the server itself, by the look of its name?
    pub(crate) fn is_local(&self, host: &str) -> bool {
        crate::address::is_loopback_host(&self.meant(host, 0).host)
    }
}

/// On the way to the network around this computer the engine says who asks only in the Referer. A page there that wants none would be cut off from itself,
/// so it gets the nearest thing: other sites still hear nothing.
fn says_who_asks(headers: &mut Headers) {
    // The last word counts.
    if headers.text("referrer-policy").is_some_and(|p| p.rsplit(',').next().is_some_and(|p| p.trim().eq_ignore_ascii_case("no-referrer"))) {
        headers.remove("referrer-policy");
        headers.push("Referrer-Policy", "same-origin");
    }
}

/// Only WebSockets. Anything else a connection can be turned into is not offered to the server.
fn wants_socket(request: &Request) -> bool {
    let h = &request.headers;
    request.method == "GET"
        && request.body.is_empty()
        && h.lists("connection", "upgrade")
        && h.text("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"))
}

/// One line that cannot turn into a second header.
fn is_clean(text: &str) -> bool {
    !text.is_empty() && !text.contains(|c: char| c.is_ascii_control())
}

/// The request as the server gets it.
pub(crate) fn outgoing(request: Request, to: &Address, socket: bool) -> Sending {
    let Request { method, mut headers, body, .. } = request;
    let had_length = headers.has("content-length");
    headers.0.retain(|(k, _)| !is_hop(k) && !k.eq_ignore_ascii_case("content-length"));
    if !headers.has("host") {
        headers.0.insert(0, ("Host".into(), to.place().into_bytes()));
    }
    let shape = body.length().map_or(Shape::Chunks, Shape::Exactly);
    match shape {
        Shape::Exactly(0) if socket || (!had_length && matches!(method.as_str(), "GET" | "HEAD" | "DELETE" | "OPTIONS" | "TRACE")) => {}
        Shape::Exactly(n) => headers.push("Content-Length", n.to_string()),
        _ => headers.push("Transfer-Encoding", "chunked"),
    }
    if socket {
        headers.push("Upgrade", "websocket");
    }
    headers.push("Connection", if socket { "Upgrade" } else { "keep-alive" });
    let mut head = format!("{method} {} HTTP/1.1\r\n", to.path).into_bytes();
    headers.write(&mut head);
    head.extend_from_slice(b"\r\n");
    Sending { method, head, body, shape, socket }
}

pub(crate) fn is_hop(name: &str) -> bool {
    HOP.iter().any(|h| h.eq_ignore_ascii_case(name))
}
