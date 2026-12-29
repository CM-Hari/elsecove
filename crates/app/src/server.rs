//! Servers: the login, the proxy its pages go through, and the two profiles of its pages.
//!
//! Work that waits happens on other threads and comes back to the main thread with the server's `turn`. If you disconnected in the meantime the number is another one,
//! and what comes back is thrown away.
use crate::{
    app::{Answer, App, How, on_app},
    facts::Known,
    history,
    requests::recorder,
    saved::{SYSTEM, THIS, profile_id},
    screens::NAME,
};
use base::machine::{Fault, Kind, Later, Machine};
use engine::{Guard, Profile, Reply, Site, View, on_main};
use gate::{Event, Gate, Grants, MARK, Proxy, Resolve, SCRIPT, Setup, What};
use link::{
    News, Options, SshLink,
    hosts::{Config, destination},
    resolve::{Resolver, own_addresses},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, TcpListener},
    rc::Rc,
    sync::{
        Arc, LazyLock, Mutex, RwLock,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use tokio::{
    runtime::Runtime,
    sync::{broadcast::error::RecvError, oneshot},
    time::sleep,
};

/// Everything that waits runs here.
pub static WORK: LazyLock<Runtime> =
    LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().expect("the app cannot work without threads"));

pub const PROFILES: [(&str, gate::Profile); 2] = [("dev", gate::Profile::Dev), ("web", gate::Profile::Web)];

/// Called when a connection is there, or with the reason why it is not. An empty reason: the person stopped it.
pub type Then = Box<dyn FnOnce(&mut App, Result<(), String>)>;

#[derive(Default)]
pub struct Server {
    destination: String,
    pub status: &'static str,
    pub error: String,
    pub grants: Arc<Grants>,
    /// Why the proxy refused or could not reach an address.
    pub reasons: Arc<Mutex<HashMap<String, String>>>,
    pub link: Option<Arc<SshLink>>,
    live: Option<Live>,
    pub profiles: HashMap<&'static str, Profile>,
    turn: u32,
    then: Vec<Then>,
    /// Hidden pages that show whether localhost leads where it should.
    tries: Vec<View>,
}

impl Server {
    pub fn gate(&self) -> Option<&Gate> {
        self.live.as_ref().map(|l| &l.gate)
    }

    /// The port of the proxy that this profile's pages use.
    pub fn port(&self, kind: &str) -> Option<u16> {
        let i = PROFILES.iter().position(|p| p.0 == kind)?;
        Some(self.live.as_ref()?.proxies[i].0.port())
    }
}

/// What a connection consists of. It ends when this is dropped.
struct Live {
    gate: Gate,
    names: Arc<Names>,
    proxies: Vec<(Proxy, Arc<AtomicI32>)>,
    trap: Arc<Trap>,
}

/// Names as the server sees them.
struct Names {
    resolver: Resolver,
    own: RwLock<Option<Arc<HashSet<IpAddr>>>>,
}

impl Names {
    /// A server's addresses change, for example when a VPN or a container starts. An answer that cannot be read leaves the last good one in place.
    async fn look(&self, machine: &dyn Machine) {
        if let Some(now) = own_addresses(machine).await
            && let Ok(mut own) = self.own.write()
        {
            *own = Some(Arc::new(now));
        }
    }
}

impl Resolve for Names {
    fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>> {
        Box::pin(self.resolver.lookup(name))
    }

    fn own(&self) -> Option<Arc<HashSet<IpAddr>>> {
        self.own.read().ok()?.clone()
    }
}

/// A port of this Mac that no page of a server may ever reach. Before the first real page, one of each profile tries. If it arrives here instead of at the proxy, this
/// version of macOS sends localhost around the proxy, and the connection is given up.
pub struct Trap {
    port: u16,
    caught: AtomicBool,
    /// Which profiles arrived where they should.
    good: Mutex<HashSet<&'static str>>,
    over: AtomicBool,
}

impl Trap {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn set() -> std::io::Result<Arc<Self>> {
        let four = TcpListener::bind("127.0.0.1:0")?;
        let port = four.local_addr()?.port();
        let six = TcpListener::bind(("::1", port)).ok();
        let trap = Arc::new(Self { port, caught: AtomicBool::new(false), good: Mutex::default(), over: AtomicBool::new(false) });
        for listener in std::iter::once(four).chain(six) {
            listener.set_nonblocking(true)?;
            let trap = trap.clone();
            thread::spawn(move || {
                while !trap.over.load(SeqCst) {
                    if listener.accept().is_ok() {
                        trap.caught.store(true, SeqCst);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            });
        }
        Ok(trap)
    }

    /// True when a request was one of the tries.
    pub fn meets(&self, e: &Event) -> bool {
        let mine = !self.over.load(SeqCst) && e.target.ends_with(&format!(":{}", self.port));
        if mine
            && e.what == What::Blocked
            && let Ok(mut good) = self.good.lock()
        {
            good.insert(e.profile.name());
        }
        mine
    }

    pub async fn result(&self) -> Result<(), String> {
        let start = Instant::now();
        loop {
            sleep(Duration::from_millis(15)).await;
            let all = self.good.lock().is_ok_and(|g| g.len() == PROFILES.len());
            let caught = self.caught.load(SeqCst);
            if caught || all || start.elapsed() > Duration::from_secs(6) {
                self.over.store(true, SeqCst);
                return if all && !caught {
                    Ok(())
                } else {
                    Err(format!(
                        "{NAME} cannot keep the server’s localhost apart from the one of {THIS} here, so it did not connect. This version of {SYSTEM} may be too new for it."
                    ))
                };
            }
        }
    }
}

/// Logs in and starts the proxies.
async fn make(
    name: String,
    link: Arc<SshLink>,
    grants: Arc<Grants>,
    reasons: Arc<Mutex<HashMap<String, String>>>,
    turn: u32,
    marks: Option<[String; 2]>,
) -> Result<Live, Fault> {
    link.connect().await?;
    let machine: Arc<dyn Machine> = link.clone();
    let names = Arc::new(Names { resolver: Resolver::new(machine.clone()), own: RwLock::default() });
    names.look(&*machine).await;
    let trap = Trap::set().map_err(|e| Fault::new(Kind::Other, e.to_string()))?;
    let mut setup = Setup::new(NAME, machine, names.clone(), grants);
    setup.marks = marks;
    let (at, seen) = (name.clone(), trap.clone());
    setup.tell = Box::new(move |e| {
        if seen.meets(&e) || !matches!(e.what, What::Blocked | What::Failed) {
            return;
        }
        if let (Ok(mut all), Some(why)) = (reasons.lock(), &e.why) {
            all.insert(e.target.clone(), why.clone());
        }
        let name = at.clone();
        on_main(move |_| on_app(|a| a.refused(&name, turn, &e)));
    });
    let trapped = format!("//localhost:{}/", trap.port);
    setup.record = Some(recorder(name.clone(), move |url| url.contains(&trapped)));
    let at = name.clone();
    setup.cookies = Box::new(move |asker, address| {
        let (tell, told) = oneshot::channel();
        let (name, tell) = (at.clone(), Mutex::new(Some(tell)));
        on_main(move |_| {
            on_app(|a| {
                if let Some(p) = a.servers.get(&name).and_then(|s| s.profiles.get(asker.profile.name())) {
                    p.cookies(&address, move |all| {
                        if let Some(tell) = tell.lock().ok().and_then(|mut t| t.take()) {
                            let _ = tell.send(all);
                        }
                    });
                }
            });
        });
        Box::pin(async move { told.await.ok().filter(|c: &String| !c.is_empty()) })
    });
    let at = name.clone();
    setup.set_cookies = Box::new(move |asker, address, all| {
        let name = at.clone();
        on_main(move |_| {
            on_app(|a| {
                if let Some(p) = a.servers.get(&name).and_then(|s| s.profiles.get(asker.profile.name())) {
                    p.set_cookies(&address, &all);
                }
            });
        });
    });
    let gate = Gate::new(setup)?;
    let mut proxies = Vec::new();
    for (kind, profile) in PROFILES {
        let at = name.clone();
        proxies.push(only_ours(&gate, profile, move |a| a.servers.get(&at).and_then(|s| s.profiles.get(kind)).map_or(0, Profile::network)).await?);
    }
    Ok(Live { gate, names, proxies, trap })
}

/// A proxy for one profile. `network` finds the process that makes the connections of its pages.
pub async fn only_ours(
    gate: &Gate,
    profile: gate::Profile,
    network: impl Fn(&mut App) -> i32 + Send + Sync + 'static,
) -> Result<(Proxy, Arc<AtomicI32>), Fault> {
    let (pid, port, network) = (Arc::new(AtomicI32::new(0)), Arc::new(AtomicI32::new(0)), Arc::new(network));
    let (known, to) = (pid.clone(), port.clone());
    let proxy = Proxy::start(gate.clone(), profile, move |from| ours(&network, &known, from.port(), to.load(SeqCst) as u16)).await?;
    port.store(proxy.port().into(), SeqCst);
    Ok((proxy, pid))
}

/// Only this app and the process that makes the connections of its pages may use a proxy: any other program on this Mac could try. The number of that process is known once a page
/// has started to load, and is another one after a crash.
fn ours(network: &Arc<impl Fn(&mut App) -> i32 + Send + Sync + 'static>, pid: &Arc<AtomicI32>, from: u16, to: u16) -> bool {
    let start = Instant::now();
    loop {
        let known = pid.load(SeqCst);
        if engine::owns(known, from, to) || engine::owns(std::process::id().cast_signed(), from, to) {
            return true;
        }
        let (tell, told) = std::sync::mpsc::channel();
        let network = network.clone();
        on_main(move |_| on_app(|a| _ = tell.send(network(a))));
        let now = told.recv_timeout(Duration::from_secs(2)).unwrap_or(0);
        pid.store(now, SeqCst);
        if (now != 0 && now == known) || start.elapsed() > Duration::from_secs(2) {
            return false;
        }
        if now == 0 {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

/// ssh's own words, minus the parts that only make sense in a terminal.
pub fn plain(words: &str) -> String {
    let m = words.strip_prefix("ssh could not connect: ").unwrap_or(words).trim();
    let low = m.to_lowercase();
    let has = |s: &str| low.contains(s);
    if has("host key verification failed") || has("identification has changed") {
        return if m.contains("CHANGED") {
            "The server's identity has changed since you last connected. Someone may be intercepting the connection, or the server was reinstalled. Check with whoever runs it before connecting again.".into()
        } else {
            format!("The server was not confirmed, so {NAME} did not connect.")
        };
    }
    for (sign, text) in [
        ("permission denied", "The server refused the login. Check the user name, key or password."),
        ("could not resolve hostname", "No server was found with that name."),
        ("timed out", "The server did not answer. Check that it is on and that you are online."),
        ("refused", "The server is there but is not accepting SSH connections on that port."),
    ] {
        if has(sign) {
            return text.into();
        }
    }
    let lines: Vec<&str> = m.split('\n').filter(|l| !["Warning", "Pseudo-terminal", "**"].iter().any(|s| l.starts_with(s))).collect();
    let last = lines[lines.len().saturating_sub(2)..].join(" ");
    if last.is_empty() { "ssh could not connect.".into() } else { last }
}

impl App {
    fn config(&self) -> Config {
        // A test never reads the person's own list of servers.
        if self.passing { Config::of(self.folder.clone()) } else { Config::default() }
    }

    pub fn server_names(&self) -> Vec<String> {
        let mut all = self.config().names();
        all.extend(self.store.now.servers.keys().filter(|n| !all.contains(n)).cloned().collect::<Vec<_>>());
        all
    }

    /// The server with this name, made ready but not connected. Nothing when it is no name of a server.
    fn server(&mut self, name: &str) -> Option<&mut Server> {
        if self.is_local(name) {
            return None;
        }
        if !self.servers.contains_key(name) {
            let to = if self.config().names().iter().any(|n| n == name) { name.to_string() } else { destination(name)? };
            if to.starts_with('-') {
                return None;
            }
            let ports =
                self.store.now.servers.get(name).and_then(|s| s["allowed"].as_array()).into_iter().flatten().filter_map(|p| u16::try_from(p.as_u64()?).ok());
            let grants = Arc::new(Grants::new(ports));
            self.servers.insert(name.into(), Server { destination: to, status: "idle", grants, ..Server::default() });
        }
        self.servers.get_mut(name)
    }

    /// For websites of your own spaces that leave through this server: which connection it is, who dials, and who looks names up. Nothing when there is none.
    pub fn way_through(&self, name: &str) -> Option<(u32, Arc<dyn Machine>, Arc<dyn Resolve>)> {
        let s = self.servers.get(name).filter(|s| matches!(s.status, "up" | "down"))?;
        Some((s.turn, s.link.clone()?, s.live.as_ref()?.names.clone()))
    }

    /// Calls `then` once the server is connected, and connects it for that if it has to.
    pub fn when_up(&mut self, name: &str, then: Then) {
        if self.is_local(name) {
            return then(self, Ok(()));
        }
        let Some(s) = self.server(name) else { return then(self, Err("No server was found with that name.".into())) };
        match s.status {
            "up" | "down" => then(self, Ok(())),
            "connecting" => s.then.push(then),
            _ => {
                s.then.push(then);
                self.start_connecting(name);
            }
        }
    }

    fn start_connecting(&mut self, name: &str) {
        let args = std::env::var(crate::own_key("SSH_ARGS")).map(|a| a.split(' ').map(Into::into).collect()).unwrap_or_default();
        let Some(desk) = self.desk.as_ref() else { return self.connected(name, 0, Err("The app could not get ready to ask for a password.".into())) };
        #[cfg(unix)]
        let asks = Options { env: Some(desk.env(name)), ..Options::default() };
        #[cfg(windows)]
        let asks = Options { ask: Some(desk.asker(name)), ..Options::default() };
        // Pages that WebKit kept on disk carry the marks of the first time.
        let marks = self.store.now.servers.get(name).and_then(|s| serde_json::from_value(s["marks"].clone()).ok());
        let Some(s) = self.servers.get_mut(name) else { return };
        s.turn += 1;
        (s.status, s.error) = ("connecting", String::new());
        let turn = s.turn;
        let options = Options { args, connect_timeout: Duration::from_secs(180), ..asks };
        let link = match SshLink::new(&s.destination, options) {
            Ok(link) => Arc::new(link),
            Err(e) => return self.connected(name, turn, Err(e.words)),
        };
        s.link = Some(link.clone());
        let (work, name) = (make(name.into(), link, s.grants.clone(), s.reasons.clone(), turn, marks), name.to_string());
        WORK.spawn(async move {
            let live = work.await.map_err(|e| e.words);
            on_main(move |_| on_app(|a| a.logged_in(&name, turn, live)));
        });
        self.home_rev += 1;
        self.push();
    }

    /// The login is there. Now the profiles are made, and pages show that localhost really is the server's.
    fn logged_in(&mut self, name: &str, turn: u32, live: Result<Live, String>) {
        let (main, lasting, seed) = (self.main, self.lasting(), self.store.now.seed.clone());
        let Some(s) = self.servers.get_mut(name).filter(|s| s.turn == turn) else { return };
        let live = match live {
            Ok(live) => live,
            Err(why) => return self.connected(name, turn, Err(plain(&why))),
        };
        for ((kind, _), (proxy, _)) in PROFILES.iter().zip(&live.proxies) {
            let id = lasting.then(|| profile_id(&seed, &format!("{name}-{kind}")));
            match Profile::through(main, id, proxy.port()) {
                Some(p) => s.profiles.insert(kind, p),
                None => {
                    let why = format!("This version of {SYSTEM} no longer lets {NAME} open a server’s pages through the connection, so it did not connect.");
                    return self.connected(name, turn, Err(why));
                }
            };
        }
        let trap = live.trap.clone();
        s.live = Some(live);
        let mut tries = Vec::new();
        for (kind, _) in PROFILES {
            let Some(site) = self.site(name, kind) else {
                return self.connected(name, turn, Err(format!("{NAME} is not ready to protect {THIS}’s own localhost. Try again.")));
            };
            let view = View::page(main, &site, Rc::new(|_| {}));
            view.load(&format!("http://localhost:{}/", trap.port));
            tries.push(view);
        }
        if let Some(s) = self.servers.get_mut(name) {
            s.tries = tries;
        }
        let name = name.to_string();
        WORK.spawn(async move {
            let result = trap.result().await;
            on_main(move |_| on_app(|a| a.connected(&name, turn, result)));
        });
    }

    fn connected(&mut self, name: &str, turn: u32, result: Result<(), String>) {
        let Some(s) = self.servers.get_mut(name).filter(|s| turn == 0 || s.turn == turn) else { return };
        let then = std::mem::take(&mut s.then);
        s.tries.clear();
        match &result {
            Ok(()) => {
                s.status = "up";
                if let (Some(link), Some(live)) = (s.link.clone(), &s.live) {
                    WORK.spawn(listen(name.to_string(), turn, link, live.names.clone()));
                }
                self.used(name);
                self.refresh(name);
            }
            Err(why) => {
                self.let_go(name);
                if let Some(s) = self.servers.get_mut(name) {
                    // Stopped on purpose is no failure.
                    (s.status, s.error) = if why == "stopped" { ("idle", String::new()) } else { ("failed", why.clone()) };
                }
            }
        }
        self.home_rev += 1;
        self.turned(name);
        for f in then {
            f(self, result.clone());
        }
        self.draw_terminal();
        self.push();
    }

    /// Writes down when a server was last connected.
    fn used(&mut self, name: &str) {
        let marks = self.servers.get(name).and_then(|s| s.live.as_ref()).map(|l| PROFILES.map(|p| l.gate.mark(p.1).to_string()));
        let s = self.store.now.servers.entry(name).or_insert_with(|| json!({}));
        s["last"] = json!(history::now() as u64);
        if let Some(marks) = marks {
            s["marks"] = json!(marks);
        }
        self.keep();
    }

    fn moved(&mut self, name: &str, turn: u32, up: bool) {
        if let Some(s) = self.servers.get_mut(name).filter(|s| s.turn == turn && matches!(s.status, "up" | "down")) {
            s.status = if up { "up" } else { "down" };
            self.turned(name);
            self.extra_moved(name, up);
            self.home_rev += 1;
            self.draw_terminal();
            self.push();
        }
    }

    /// Ends the connection and everything that used it.
    fn let_go(&mut self, name: &str) {
        for t in self.tabs.iter_mut().filter(|t| t.space == name) {
            t.sleep();
        }
        self.order = None;
        self.known.remove(name);
        if let Some(s) = self.servers.get_mut(name) {
            s.turn += 1;
            s.tries.clear();
            s.profiles.clear();
            s.live = None;
            if let Some(link) = s.link.take() {
                link.stop();
            }
            if let Ok(mut reasons) = s.reasons.lock() {
                reasons.clear();
            }
        }
    }

    pub fn disconnect(&mut self, name: &str) {
        let Some(s) = self.servers.get_mut(name) else { return };
        s.status = "idle";
        s.error.clear();
        let then = std::mem::take(&mut s.then);
        self.shut_extra(name);
        self.front.remove(name);
        self.let_go(name);
        self.turned(name);
        for f in then {
            f(self, Err(String::new()));
        }
        self.home_rev += 1;
        self.draw_terminal();
        self.push();
    }

    /// How pages of a server are opened: through its proxy, marked, and kept away from this Mac's own localhost. Nothing when that cannot be promised.
    pub fn site(&self, name: &str, kind: &'static str) -> Option<Site<'_>> {
        let s = self.servers.get(name)?;
        let profile = PROFILES.iter().find(|p| p.0 == kind)?.1;
        let mark = s.live.as_ref()?.gate.mark(profile).to_string();
        let guard = Some(Guard { mark: (MARK.into(), mark), fence: self.fence.clone()? });
        Some(Site {
            profile: s.profiles.get(kind)?,
            script: Some(SCRIPT),
            teller: self.requests.teller(true),
            guard,
            own: None,
            may: crate::pages::may(kind, s.grants.clone(), true),
            // They would leave from this computer, not from the server.
            calls: false,
        })
    }

    /// A page of a server was refused something. If that is a port you may want to allow, you are asked.
    fn refused(&mut self, name: &str, turn: u32, e: &Event) {
        self.explain(name, &e.target, e.why.as_deref().unwrap_or_default());
        let Some(s) = self.servers.get(name).filter(|s| s.turn == turn) else { return };
        let (Some(port), "dev") = (e.port, e.profile.name()) else { return };
        if s.grants.has(port) {
            return;
        }
        let mine = |i: &usize| self.tabs[*i].space == name && self.tabs[*i].profile == "dev";
        if let Some(i) = self.current().filter(mine).or_else(|| (0..self.tabs.len()).find(mine)) {
            self.ask_for_port(i, port, name);
        }
    }

    /// Allows a port of a server for good.
    pub fn allow(&mut self, name: &str, port: u16) {
        if let Some(s) = self.servers.get(name) {
            s.grants.allow(port);
        }
        let mine = self.store.now.servers.entry(name).or_insert_with(|| json!({}));
        let mut ports: Vec<u64> = mine["allowed"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        if !ports.contains(&port.into()) {
            ports.push(port.into());
        }
        mine["allowed"] = json!(ports);
        self.keep();
    }

    pub fn status_of(&self, name: &str) -> &'static str {
        if self.is_local(name) { "up" } else { self.servers.get(name).map_or("idle", |s| s.status) }
    }

    /// For the list of servers and the start page: those that are connected first, then by when you used them.
    pub fn server_list(&self) -> Vec<Value> {
        let config: HashMap<String, Option<String>> = self.config().addresses().into_iter().collect();
        let mut names = self.server_names();
        names.extend(self.servers.iter().filter(|(n, s)| s.status != "idle" && !names.contains(n)).map(|(n, _)| n.clone()).collect::<Vec<_>>());
        let mut all: Vec<(bool, u64, Value)> = names
            .into_iter()
            .filter(|n| config.get(n).is_none_or(Option::is_some))
            .map(|n| {
                let (s, kept, (hue, tone, icon)) = (self.servers.get(&n), self.store.now.servers.get(&n), self.look_of(&n));
                let known = self.known.get(&n);
                let last = kept.and_then(|k| k["last"].as_f64()).unwrap_or(0.) as u64;
                let mine = kept.is_some() || self.store.now.order.contains(&n) || !config.contains_key(&n);
                let v = json!({
                    "name": n, "at": config.get(&n).cloned().flatten().unwrap_or_default(), "hue": hue, "tone": tone, "icon": icon, "mine": mine, "last": last,
                    "status": s.map_or("idle", |s| s.status), "error": s.map_or("", |s| &s.error), "load": known.and_then(|k| k.health.as_ref()).map(|h| h.load), "memory": known.and_then(|k| k.health.as_ref()?.memory), "disk": known.and_then(|k| k.health.as_ref()?.disk),
                    "listed": config.contains_key(&n), "apps": known.and_then(Known::likely),
                });
                (s.is_some_and(|s| s.status == "up"), last, v)
            })
            .collect();
        all.sort_by_key(|v| std::cmp::Reverse((v.0, v.1)));
        all.into_iter().map(|v| v.2).collect()
    }

    pub fn act_on_server(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        let name = d.as_str().unwrap_or_default().trim().to_string();
        const HOW: &str = "Type a server as name, user@host or user@host:22.";
        match kind {
            "connect" => {
                if !self.is_local(&name) && self.server(&name).is_none() {
                    return Some(Ok(Some(json!(HOW))));
                }
                if !self.store.now.order.contains(&name) {
                    self.store.now.order.push(name.clone());
                }
                self.enter(&name);
                let reply = self.reply.take();
                // The start page shows why it did not work.
                self.when_up(&name, Box::new(move |_, _| answer(reply, &Value::Null)));
            }
            // From the Servers window: you stay where you are until the server answers. It becomes a space only then.
            "join" => {
                if self.server(&name).is_none() {
                    return Some(Ok(Some(json!({ "failed": HOW }))));
                }
                let (reply, joined) = (self.reply.take(), name.clone());
                self.when_up(
                    &name,
                    Box::new(move |a, up| match up {
                        Ok(()) => {
                            if !a.store.now.order.contains(&joined) {
                                a.store.now.order.push(joined.clone());
                            }
                            a.used(&joined);
                            answer(reply, &json!({}));
                        }
                        Err(why) => answer(reply, &json!({ "failed": why })),
                    }),
                );
                self.push();
            }
            "disconnect" => {
                let gone = name.to_string();
                self.when_let_go(Some(&name), move |a| a.disconnect(&gone));
            }
            _ if self.act_on_exit(kind, d) => {}
            "serverList" => return Some(Ok(Some(json!(self.server_list())))),
            "answer" => {
                let text = match &d["answer"] {
                    Value::Null => None,
                    Value::String(s) => Some(s.clone()),
                    other => Some(other.to_string()),
                };
                self.answer(d["id"].as_u64().unwrap_or(0) as u32, text);
            }
            _ => return None,
        }
        Some(Ok(None))
    }

    /// Opens an address in a space whose server is not connected yet.
    pub fn open_later(&mut self, space: &str, url: &str, how: How) -> Option<String> {
        let (reply, url) = (self.reply.take(), url.to_string());
        self.when_up(
            space,
            Box::new(move |a, up| match up {
                Ok(()) => {
                    let gone = how.tab.is_some_and(|id| a.at(id).is_none());
                    let error = if gone { None } else { a.open(&url, how) };
                    answer(reply, &json!(error));
                }
                Err(why) => answer(reply, &json!(why)),
            }),
        );
        None
    }
}

pub fn answer(reply: Option<Reply>, with: &Value) {
    if let Some(reply) = reply {
        reply.send(&with.to_string());
    }
}

/// Follows a connection until it is given up.
async fn listen(name: String, turn: u32, link: Arc<SshLink>, names: Arc<Names>) {
    let mut news = link.news();
    loop {
        let up = match news.recv().await {
            Ok(News::Up) => true,
            Ok(News::Down) => false,
            Ok(News::Retry(_)) | Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        let name = name.clone();
        on_main(move |_| on_app(|a| a.moved(&name, turn, up)));
        if up {
            names.look(&*link).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn says_why_a_login_failed_in_plain_words() {
        for (from, to) in [
            ("ssh could not connect: user@host: Permission denied (publickey).", "The server refused the login. Check the user name, key or password."),
            ("ssh: Could not resolve hostname nowhere: nodename nor servname provided", "No server was found with that name."),
            ("ssh: connect to host h port 22: Connection refused", "The server is there but is not accepting SSH connections on that port."),
            ("ssh: connect to host h port 22: Operation timed out", "The server did not answer. Check that it is on and that you are online."),
            ("Warning: Permanently added 'h'\nfirst\nsecond\nthird", "second third"),
            ("", "ssh could not connect."),
        ] {
            assert_eq!(plain(from), to);
        }
        assert!(plain("@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @").starts_with("The server's identity has changed"));
        assert!(plain("Host key verification failed.").contains("was not confirmed"));
    }
}
