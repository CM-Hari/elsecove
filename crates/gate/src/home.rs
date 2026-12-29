//! The rules for the pages of your own spaces, where localhost is this computer. A page may call things as close to home as itself, or further away: so a site on the
//! internet cannot reach what runs on your localhost or your router, and a page from your router cannot reach localhost.
//!
//! The engine labels a request with the page it comes from only on its way to localhost. So the app says here where its tabs go ([`Home::leaves`]). For everything else
//! the Origin or the Referer has to name the page, and a request nobody can be found for is refused.
use crate::address::{closeness, is_local_name, unbracket};
use crate::permits::{Grants, lock};
use crate::policy::{Facts, Place, Profile, Resolve, decide};
use crate::web::Address;
use base::machine::{Fault, Kind, Machine};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU16, Ordering::SeqCst};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// How far the internet is reached from here.
#[derive(Clone)]
pub enum Way {
    /// Straight from this computer.
    Open,
    /// Through a server, which also looks the names up. Looking them up here as well would tell your own network what you open.
    Through(Arc<dyn Machine>, Arc<dyn Resolve>),
    /// Not at all. The words say why.
    Shut(String),
}

/// Who sends a tab to an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By<'a> {
    /// The app, after [`Home::sends`]. Without that it was the person.
    You,
    /// A page of this host. Empty when nobody knows which.
    Page(&'a str),
    /// The address the tab was on its way to sends it on. Everyone on the way counts.
    Next(&'a str),
}

/// A tab, or a frame in it, sets off.
#[derive(Debug, Clone, Copy)]
pub struct Step<'a> {
    pub tab: u32,
    pub url: &'a str,
    pub by: By<'a>,
    pub get: bool,
    pub frame: bool,
}

/// Where a tab goes, and all the hosts that had a say in it.
#[derive(Clone)]
struct Trip {
    tab: u32,
    to: Address,
    get: bool,
    frame: bool,
    by: Vec<String>,
    since: Instant,
}

#[derive(Default)]
struct Memory {
    /// The lowest answer each name ever gave, and the order in which the names came.
    seen: HashMap<String, u8>,
    order: VecDeque<String>,
    /// What the app is about to open, and who chose it.
    sends: HashMap<u32, (String, Option<String>)>,
    trips: VecDeque<Trip>,
    /// Who had a say in where each tab is going now.
    now: HashMap<u32, Vec<String>>,
    /// What each tab has shown near home.
    been: HashMap<u32, HashMap<String, u8>>,
    /// Hosts near home that a tab was let through to. Encrypted connections do not say who asks, so these are the ones they may go to.
    opened: HashMap<String, u8>,
}

pub struct Home {
    names: Arc<dyn Resolve>,
    /// The engine itself keeps pages from calling written-out addresses near home over https.
    fenced: bool,
    /// A port that nobody may reach, or 0. The app tries it once, to see that localhost does come through here.
    never: AtomicU16,
    way: RwLock<Way>,
    memory: Mutex<Memory>,
    /// Hears when a tab was not let through: which one, where to, and who sent it. Then the person can be asked.
    asks: Option<Asks>,
}

type Asks = Box<dyn Fn(u32, String, String) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Says {
    Yes,
    No,
    /// No, but the person is asked about it.
    Asked,
}

impl From<bool> for Says {
    fn from(yes: bool) -> Self {
        if yes { Self::Yes } else { Self::No }
    }
}

/// A trip that did not turn into a request by then came from the engine's own store.
const SOON: Duration = Duration::from_secs(20);

/// How close to home a host is by the look of it: 0 the internet, 1 the network around this computer, 2 this computer. None for a name, which only a lookup can tell.
pub fn literal(host: &str) -> Option<u8> {
    let host = unbracket(host);
    if is_local_name(host) { Some(2) } else { closeness(host) }
}

fn host_of(url: &str) -> Option<String> {
    let a = Address::parse(url).filter(|a| matches!(a.scheme.as_str(), "http" | "https" | "ws" | "wss"))?;
    Some(unbracket(&a.host).to_owned())
}

fn at(host: &str, port: u16) -> String {
    format!("{}:{port}", unbracket(host))
}

impl Home {
    /// `names` looks names up on this computer.
    pub fn new(names: Arc<dyn Resolve>, fenced: bool) -> Self {
        Self { names, fenced, never: AtomicU16::new(0), way: RwLock::new(Way::Open), memory: Mutex::default(), asks: None }
    }

    pub fn asking(mut self, asks: impl Fn(u32, String, String) + Send + Sync + 'static) -> Self {
        self.asks = Some(Box::new(asks));
        self
    }

    /// Shuts this port for everybody, or none with 0.
    pub fn never(&self, port: u16) {
        self.never.store(port, SeqCst);
    }

    /// Chooses the way out. The caller also has to cut what is open, see [`crate::Gate::forget`] and [`crate::Proxy::cut`].
    pub fn leave(&self, way: Way) {
        if let Ok(mut now) = self.way.write() {
            *now = way;
        }
        let mut m = lock(&self.memory);
        m.seen.clear();
        m.order.clear();
    }

    fn way(&self) -> Way {
        self.way.read().map_or_else(|_| Way::Shut("The way out is not known.".into()), |w| w.clone())
    }

    /// The app is about to open something in this tab. `by` is the host that chose the address, or None when the person did.
    pub fn sends(&self, tab: u32, url: &str, by: Option<&str>) {
        let mut m = lock(&self.memory);
        m.sends.insert(tab, (url.into(), by.map(Into::into)));
        // You typed the address yourself, so its name is looked at afresh.
        if let Some(host) = host_of(url).filter(|_| by.is_none()) {
            m.seen.remove(&host);
            m.order.retain(|n| *n != host);
        }
    }

    /// The engine says where something goes, before it asks for it.
    pub fn leaves(&self, step: Step) {
        let Step { tab, url, get, frame, .. } = step;
        let Some(to) = Address::parse(url) else { return };
        let mut m = lock(&self.memory);
        let by = match step.by {
            By::You => {
                let mine = m.sends.get(&tab).is_some_and(|s| Address::parse(&s.0).as_ref() == Some(&to));
                mine.then(|| m.sends.remove(&tab)).flatten().and_then(|s| s.1).into_iter().collect()
            }
            By::Page(host) => vec![unbracket(host).to_owned()],
            By::Next(host) => {
                let mut all = m.now.get(&tab).cloned().unwrap_or_default();
                all.push(unbracket(host).to_owned());
                all
            }
        };
        if !frame {
            m.now.insert(tab, by.clone());
        }
        m.trips.retain(|t| t.since.elapsed() < SOON);
        if m.trips.len() >= 200 {
            m.trips.pop_front();
        }
        m.trips.push_back(Trip { tab, to, get, frame, by, since: Instant::now() });
    }

    /// A tab was closed.
    pub fn gone(&self, tab: u32) {
        let mut m = lock(&self.memory);
        m.sends.remove(&tab);
        m.now.remove(&tab);
        m.been.remove(&tab);
        m.trips.retain(|t| t.tab != tab);
    }

    /// Has this tab shown that place before? Then a page may send it back there.
    pub fn been(&self, tab: u32, url: &str) -> bool {
        let Some(to) = Address::parse(url) else { return false };
        lock(&self.memory).been.get(&tab).is_some_and(|b| b.contains_key(&at(&to.host, to.port_or_usual())))
    }

    /// How close a host is, as far as that is known without a lookup.
    pub fn known(&self, host: &str) -> u8 {
        literal(host).or_else(|| lock(&self.memory).seen.get(unbracket(host)).copied()).unwrap_or(0)
    }

    /// Every address of a name. Behind a server none, because then the server judges it.
    async fn look(&self, host: &str) -> Result<Vec<String>, Fault> {
        if matches!(self.way(), Way::Open) { self.names.lookup(host).await } else { Ok(Vec::new()) }
    }

    /// A page keeps the lowest answer its name ever gave, because a name can point to the internet while the page loads and to localhost a moment later.
    pub async fn page(&self, host: &str) -> u8 {
        if let Some(near) = literal(host) {
            return near;
        }
        let now = self.look(host).await.unwrap_or_default().iter().filter_map(|a| closeness(a)).min();
        let mut m = lock(&self.memory);
        let before = m.seen.get(host).copied();
        let Some(now) = now else { return before.unwrap_or(0) };
        let low = now.min(before.unwrap_or(2));
        if m.seen.insert(host.into(), low).is_none() {
            m.order.push_back(host.into());
            if m.order.len() > 5000
                && let Some(first) = m.order.pop_front()
            {
                m.seen.remove(&first);
            }
        }
        low
    }

    /// The exact address to dial, and how close that is. All addresses of a name count, and one of them is dialled, so it cannot change after the check.
    pub(crate) async fn place(&self, host: &str, port: u16, app: &str) -> Result<(Place, u8), Fault> {
        let host = unbracket(host).to_lowercase();
        let local = is_local_name(&host);
        if let Some(near @ 2) = literal(&host) {
            return Ok((Place { host: if local { "localhost".into() } else { host }, port, local: true, or: Vec::new() }, near));
        }
        match self.way() {
            Way::Shut(why) => Err(Fault::new(Kind::Other, why)),
            Way::Through(_, names) => decide(Profile::Web, &host, port, |_| false, names.as_ref(), app).await.map(|place| (place, 0)),
            Way::Open => {
                let found = if closeness(&host).is_some() { vec![host.clone()] } else { self.names.lookup(&host).await? };
                let near = found.iter().filter_map(|a| closeness(a)).max();
                // The system puts the address first that it would use itself.
                let (Some((first, or)), Some(near)) = (found.split_first(), near) else {
                    return Err(Fault::new(Kind::Other, format!("there is no site called {host}")));
                };
                Ok((Place { host: first.clone(), port, local: near == 2, or: or.to_vec() }, near))
            }
        }
    }

    /// Who opens the connection to that place.
    pub(crate) fn machine(&self, place: &Place, here: &Arc<dyn Machine>) -> Arc<dyn Machine> {
        match self.way() {
            Way::Through(there, _) if !place.local => there,
            _ => here.clone(),
        }
    }

    fn take(&self, fits: impl Fn(&Trip) -> bool) -> Option<Trip> {
        let mut m = lock(&self.memory);
        m.trips.retain(|t| t.since.elapsed() < SOON);
        let i = m.trips.iter().rposition(fits)?;
        m.trips.remove(i)
    }

    /// A page may send a tab to what is as close to home as the page itself, or further away. After a redirect, everyone on the way counts.
    /// Two things closer than that are let through, and only as a plain GET: a page this tab has shown before, and a port you allowed, which is how a sign-in page brings you back.
    async fn tab(&self, trip: &Trip, profile: Profile, host: &str, port: u16, near: u8, grants: &Grants) -> Says {
        let mut low = 2;
        for by in &trip.by {
            low = low.min(if by.is_empty() { 0 } else { self.page(by).await });
        }
        self.page(host).await;
        let place = at(host, port);
        let mut m = lock(&self.memory);
        let shown = || m.been.get(&trip.tab).and_then(|b| b.get(&place)).is_some_and(|&b| b >= near);
        let allowed = || profile == Profile::Dev && literal(host) == Some(2) && grants.has(port);
        if near > low && (trip.frame || !trip.get || !(shown() || allowed())) {
            drop(m);
            if let Some(asks) = self.asks.as_ref().filter(|_| !trip.frame) {
                asks(trip.tab, format!("{}://{}{}", trip.to.scheme, trip.to.place(), trip.to.path), trip.by.last().cloned().unwrap_or_default());
                return Says::Asked;
            }
            return Says::No;
        }
        if near > 0 {
            if !trip.frame {
                m.been.entry(trip.tab).or_default().insert(place, near);
            }
            if m.opened.len() < 1000 {
                m.opened.insert(unbracket(host).to_owned(), near);
            }
        }
        Says::Yes
    }

    /// May this request go to a place that near?
    pub(crate) async fn may(&self, profile: Profile, to: &Address, facts: &Facts, socket: bool, near: u8, grants: &Grants) -> Says {
        if near == 2 && to.port_or_usual() == self.never.load(SeqCst) {
            return Says::No;
        }
        let trip = if socket { None } else { self.take(|t| t.to == *to) };
        if let Some(trip) = trip {
            return self.tab(&trip, profile, &to.host, to.port_or_usual(), near, grants).await;
        }
        (near == 0 || self.settles(&to.host, facts, near).await).into()
    }

    /// By what the engine wrote on the request.
    async fn settles(&self, host: &str, facts: &Facts, near: u8) -> bool {
        let named = |v: &Option<String>| v.as_deref().and_then(host_of);
        if let Some(from) = named(&facts.origin).or_else(|| named(&facts.referer)) {
            return self.page(&from).await >= near;
        }
        match facts.site.as_deref() {
            Some("none") => true, // no page can cause this one
            Some("same-origin") => self.page(unbracket(host)).await >= near,
            Some("same-site") => literal(host).is_some(),
            _ => false,
        }
    }

    /// The same for a connection that nobody can look into. Only its host is known.
    pub(crate) async fn may_open(&self, profile: Profile, host: &str, port: u16, near: u8, grants: &Grants) -> bool {
        let bare = unbracket(host).to_ascii_lowercase();
        if let Some(trip) = self.take(|t| unbracket(&t.to.host) == bare) {
            return self.tab(&trip, profile, &bare, port, near, grants).await == Says::Yes;
        }
        near == 0 || (self.fenced && literal(&bare).is_some()) || lock(&self.memory).opened.get(&bare).is_some_and(|&n| n >= near)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::machine::Later;
    use serde_json::Value;
    use std::collections::HashSet;
    use std::net::IpAddr;

    /// The address, the Origin, the Referer and Sec-Fetch-Site, and whether it may.
    type Row = (String, Option<String>, Option<String>, Option<String>, bool);

    struct Names(Mutex<HashMap<String, Vec<String>>>);
    impl Resolve for Names {
        fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>> {
            let found = lock(&self.0).get(name).cloned().unwrap_or_default();
            Box::pin(async move { Ok(found) })
        }
        fn own(&self) -> Option<Arc<HashSet<IpAddr>>> {
            Some(Arc::default())
        }
    }

    fn names() -> Arc<Names> {
        let all: [(&str, &[&str]); 7] = [
            ("pub.test", &["93.184.216.34"]),
            ("six.test", &["2606:4700::1111"]),
            ("nas.test", &["192.168.1.5"]),
            ("loop.test", &["127.0.0.1"]),
            ("both.test", &["93.184.216.34", "192.168.1.5"]),
            ("odd.test", &["::ffff:10.0.0.1"]),
            ("flip.test", &["93.184.216.34"]),
        ];
        Arc::new(Names(Mutex::new(all.iter().map(|(n, a)| (n.to_string(), a.iter().map(ToString::to_string).collect())).collect())))
    }

    async fn goes(home: &Home, profile: Profile, url: &str, facts: &Facts) -> bool {
        let to = Address::parse(url).unwrap();
        // A name that is not found leads nowhere, and that is for the connection to say.
        let near = home.place(&to.host, to.port_or_usual(), "App").await.map_or(0, |p| p.1);
        home.may(profile, &to, facts, false, near, &Grants::new([3000])).await == Says::Yes
    }

    #[tokio::test]
    async fn requests_are_judged_like_in_the_original() {
        let rows: Vec<Row> = serde_json::from_str(include_str!("../tests/golden/home-asks.json")).unwrap();
        for (url, origin, referer, site, ok) in rows {
            let home = Home::new(names(), false);
            let facts = Facts { method: "GET".into(), site: site.clone(), origin: origin.clone(), referer: referer.clone(), ..Facts::default() };
            assert_eq!(goes(&home, Profile::Dev, &url, &facts).await, ok, "{url} {origin:?} {referer:?} {site:?}");
        }
    }

    #[tokio::test]
    async fn tabs_go_where_the_original_lets_them() {
        let runs: Vec<Vec<Value>> = serde_json::from_str(include_str!("../tests/golden/home-tabs.json")).unwrap();
        let mut count = 0;
        for (n, run) in runs.iter().enumerate() {
            let names = names();
            let home = Home::new(names.clone(), false);
            for (i, s) in run.iter().enumerate() {
                if let Some(flip) = s["flip"].as_array() {
                    lock(&names.0).insert("flip.test".into(), flip.iter().map(|a| a.as_str().unwrap().into()).collect());
                    continue;
                }
                let text = |k: &str| s[k].as_str().unwrap_or_default();
                let (tab, url, get) = (s["tab"].as_u64().unwrap() as u32, text("url"), text("method") == "GET");
                let by = match text("how") {
                    "typed" => {
                        home.sends(tab, url, None);
                        By::You
                    }
                    "sent" => {
                        home.sends(tab, url, Some(text("by")));
                        By::You
                    }
                    "page" => By::Page(text("by")),
                    "again" => By::Page(text("shows")),
                    _ => By::Next(text("by")),
                };
                home.leaves(Step { tab, url, by, get, frame: false });
                let profile = if s["dev"] == true { Profile::Dev } else { Profile::Web };
                assert_eq!(goes(&home, profile, url, &Facts::default()).await, s["ok"] == true, "run {n}, step {i}: {}", Value::from(run[..=i].to_vec()));
                count += 1;
            }
        }
        assert!(count > 3500, "{count}");
    }

    #[tokio::test]
    async fn encrypted_connections_near_home_need_a_tab_that_went_there() {
        let (grants, name) = (Grants::default(), "nas.test");
        let home = Home::new(names(), true);
        let open = |host: &'static str, near| home.may_open(Profile::Web, host, 443, near, &grants);
        assert!(!open(name, 1).await && open("pub.test", 0).await);
        assert!(open("192.168.1.5", 1).await, "the engine's own rules watch over these");
        home.leaves(Step { tab: 1, url: "https://nas.test/", by: By::Page("pub.test"), get: true, frame: false });
        assert!(!open(name, 1).await);
        home.sends(1, "https://nas.test/", None);
        home.leaves(Step { tab: 1, url: "https://nas.test/", by: By::You, get: true, frame: false });
        assert!(open(name, 1).await && open(name, 1).await, "and its pictures after it");
        assert!(!Home::new(names(), false).may_open(Profile::Web, "192.168.1.5", 443, 1, &grants).await);
    }

    #[tokio::test]
    async fn a_page_cannot_reload_itself_closer_to_home() {
        let (names, bare) = (names(), Facts::default());
        let home = Home::new(names.clone(), true);
        home.sends(1, "http://flip.test/", None);
        home.leaves(Step { tab: 1, url: "http://flip.test/", by: By::You, get: true, frame: false });
        assert!(goes(&home, Profile::Web, "http://flip.test/", &bare).await);
        lock(&names.0).insert("flip.test".into(), vec!["192.168.1.1".into()]);
        home.leaves(Step { tab: 1, url: "http://flip.test/", by: By::Page("flip.test"), get: true, frame: false });
        assert!(!goes(&home, Profile::Web, "http://flip.test/", &bare).await);
        let own = Facts { method: "GET".into(), referer: Some("http://flip.test/".into()), ..Facts::default() };
        assert!(!goes(&home, Profile::Web, "http://flip.test/x", &own).await);
    }

    #[tokio::test]
    async fn the_way_out_decides_who_dials() {
        let home = Home::new(names(), true);
        home.leave(Way::Shut("not now".into()));
        assert_eq!(home.place("pub.test", 443, "App").await.unwrap_err().words, "not now");
        assert_eq!(home.place("localhost", 3000, "App").await.unwrap().1, 2, "localhost stays this computer's");
        assert_eq!(home.place("192.168.1.5", 80, "App").await.unwrap_err().words, "not now");
    }
}
