//! Your own spaces: their pages go through a gate too, whose localhost is this Mac. It keeps a site on the internet away from your own apps and your home network,
//! and it can send websites out through a server.
//!
//! If this Mac cannot do that, or has proxy settings of its own that only macOS itself can follow, the pages are opened the direct way, and rules inside WebKit keep
//! them apart. Those go by the look of an address, so there a site can still reach what a name at home stands for.
use crate::{
    app::{App, How, on_app},
    pages,
    requests::recorder,
    saved::{HERE, THIS, profile_id},
    screens::NAME,
    server::{PROFILES, Then, Trap, WORK, answer, only_ours},
};
use base::machine::{Fault, Kind, Later};
use engine::{Fence, No, Pinned, Profile, Said, Site, Trip, View, on_main};
use gate::{By, Event, Gate, Grants, Home, Proxy, Resolve, Setup, Step, Way, What};
use link::ThisComputer;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    net::IpAddr,
    rc::Rc,
    sync::{Arc, Mutex, atomic::AtomicI32},
    time::Duration,
};
use tools::{
    address::is_local,
    tell::{short, visible},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Path {
    #[default]
    Starting,
    /// Through the gate.
    Gate,
    /// The way macOS goes by itself.
    Direct,
}

#[derive(Default)]
pub struct Mine {
    how: Path,
    live: Option<Live>,
    fence: Option<Fence>,
    reasons: Arc<Mutex<HashMap<String, String>>>,
    /// What waits until the first pages can be opened.
    then: Vec<Box<dyn FnOnce(&mut App)>>,
    /// The server that websites leave through now, and which of its connections.
    way: Option<(String, u32)>,
    /// You are told once when that server goes away, not for every try.
    was_out: bool,
    /// Counts what was chosen, so that only the last one counts.
    choosing: u32,
}

impl Mine {
    pub fn reason(&self, target: &str) -> Option<String> {
        self.reasons.lock().ok()?.get(target).cloned()
    }
}

struct Live {
    gate: Gate,
    home: Arc<Home>,
    proxies: Vec<(Proxy, Arc<AtomicI32>)>,
    trap: Arc<Trap>,
}

/// Names as this Mac sees them.
struct Names;

impl Resolve for Names {
    fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>> {
        Box::pin(async move {
            let found = tokio::time::timeout(Duration::from_secs(15), tokio::net::lookup_host((name, 0))).await;
            Ok(found.ok().and_then(Result::ok).into_iter().flatten().map(|a| a.ip().to_string()).collect())
        })
    }
    /// Only a server has to be kept away from itself.
    fn own(&self) -> Option<Arc<HashSet<IpAddr>>> {
        Some(Arc::default())
    }
}

/// Does this computer send its connections through a proxy? Then only the system knows which one a site needs.
#[cfg(target_os = "linux")]
fn has_proxy() -> bool {
    let named = ["http_proxy", "https_proxy", "all_proxy"]
        .iter()
        .any(|n| [n.to_string(), n.to_uppercase()].iter().any(|n| std::env::var_os(n).is_some_and(|v| !v.is_empty())));
    // GNOME's settings, which other desktops use too. Without them there is nothing to ask.
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.system.proxy", "mode"]).output();
    named || out.is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("none"))
}

#[cfg(windows)]
use engine::has_proxy;

#[cfg(target_os = "macos")]
fn has_proxy() -> bool {
    let out = std::process::Command::new("/usr/sbin/scutil").arg("--proxy").output();
    out.is_ok_and(|o| is_on(&String::from_utf8_lossy(&o.stdout)))
}

#[cfg(any(target_os = "macos", test))]
fn is_on(settings: &str) -> bool {
    const ON: [&str; 5] = ["HTTPEnable", "HTTPSEnable", "SOCKSEnable", "ProxyAutoConfigEnable", "ProxyAutoDiscoveryEnable"];
    settings.lines().filter_map(|l| l.split_once(" : ")).any(|(k, v)| ON.contains(&k.trim()) && v.trim() == "1")
}

async fn make(grants: Arc<Grants>, reasons: Arc<Mutex<HashMap<String, String>>>) -> Result<Live, Fault> {
    let trap = Trap::set().map_err(|e| Fault::new(Kind::Other, e.to_string()))?;
    let names = Arc::new(Names);
    let asks = |tab: u32, url: String, by: String| {
        on_main(move |_| {
            on_app(|a| {
                if a.phone_at(tab).is_some() {
                    return a.phone_said(tab, Said::Wants { address: url, by, fresh: false, why: No::Closer });
                }
                if let Some(i) = a.at(tab) {
                    // An encrypted one still ends with an error, which has to be told apart from others by this.
                    if url.starts_with("http:") {
                        a.tabs[i].going.clear();
                    }
                    a.said(tab, Said::Wants { address: url, by, fresh: false, why: No::Closer });
                }
            });
        });
    };
    let home = Arc::new(Home::new(names.clone(), true).asking(asks));
    let mut setup = Setup::new(NAME, Arc::new(ThisComputer::default()), names, grants);
    setup.home = Some(home.clone());
    let seen = trap.clone();
    setup.tell = Box::new(move |e: Event| {
        if seen.meets(&e) || !matches!(e.what, What::Blocked | What::Failed) {
            return;
        }
        if let (Ok(mut all), Some(why)) = (reasons.lock(), e.why) {
            if all.len() > 1000 {
                all.clear();
            }
            all.insert(e.target, why);
        }
    });
    let trapped = format!("//localhost:{}/", trap.port());
    setup.record = Some(recorder(HERE.into(), move |url| url.contains(&trapped)));
    let gate = Gate::new(setup)?;
    let mut proxies = Vec::new();
    for (kind, profile) in PROFILES {
        proxies.push(only_ours(&gate, profile, move |a| a.profiles.get(&store(kind)).map_or(0, Profile::network)).await?);
    }
    Ok(Live { gate, home, proxies, trap })
}

/// All own spaces share their logins.
fn store(kind: &str) -> String {
    format!("this-computer-{kind}")
}

/// `this Mac` in the middle of a sentence.
fn this_mac() -> String {
    HERE.replacen('T', "t", 1)
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.trim_matches(['[', ']']).to_string())).unwrap_or_default()
}

/// Where a tab of your own spaces may go. What it is let through to is told to the gate, which looks closer: it knows what a name stands for.
fn may(home: Option<Arc<Home>>, tab: u32, profile: &'static str, grants: Arc<Grants>) -> engine::May {
    let usual = pages::may(profile, grants.clone(), false);
    let Some(home) = home else { return usual };
    Rc::new(move |t: &Trip| {
        let web = t.address.starts_with("http:") || t.address.starts_with("https:");
        if !web || t.sent || t.again {
            usual(t)?;
        } else {
            // A page this tab has shown before may be gone back to, also by a page further away.
            let near = home.known(t.by);
            let been = !t.frame && t.get && home.been(tab, t.address) && !(is_local(t.address) && profile == "web");
            if !been && near < pages::near(t.address) || (near > 0 && is_local(t.address) && profile == "web") {
                usual(t)?;
            }
            if t.window && !t.clicked {
                return Err(No::Unasked);
            }
        }
        if t.window {
            // The new window opens the address itself, but it was this page that chose it.
            home.sends(tab, t.address, Some(t.by));
        } else if web {
            let by = if t.sent {
                By::You
            } else if t.next {
                By::Next(t.by)
            } else {
                By::Page(t.by)
            };
            home.leaves(Step { tab, url: t.address, by, get: t.get, frame: t.frame });
        }
        Ok(())
    })
}

impl App {
    /// Do logins stay on disk? Not in a test, unless it is about just that.
    pub fn lasting(&self) -> bool {
        !self.passing || std::env::var_os(crate::own_key("LASTING")).is_some()
    }

    /// Gets everything ready that pages of your own spaces need.
    pub fn start_own(&mut self) {
        Fence::own(self.main, &self.folder.join("rules"), false, |fence| {
            on_app(|a| match fence {
                Ok(fence) => a.start_own_gate(fence),
                Err(why) => a.go_direct(&why),
            });
        });
    }

    fn start_own_gate(&mut self, fence: Fence) {
        self.own.fence = Some(fence);
        let (work, out) = (make(self.grants.clone(), self.own.reasons.clone()), !self.store.now.exit.is_empty());
        WORK.spawn(async move {
            // Behind a server the settings of this Mac do not matter.
            let live = if !out && tokio::task::spawn_blocking(has_proxy).await.unwrap_or(false) {
                Err(format!("{THIS} has proxy settings"))
            } else {
                work.await.map_err(|e| e.words)
            };
            on_main(move |_| {
                on_app(|a| match live {
                    Ok(live) => a.try_own(live),
                    Err(why) => a.go_direct(&why),
                });
            });
        });
    }

    /// Before the first real page, one of each profile shows that localhost does come through the proxy.
    fn try_own(&mut self, live: Live) {
        let main = self.main;
        for ((kind, _), (proxy, _)) in PROFILES.iter().zip(&live.proxies) {
            let id = self.lasting().then(|| profile_id(&self.store.now.seed, &store(kind)));
            match Profile::through(main, id, proxy.port()) {
                Some(p) => self.profiles.insert(store(kind), p),
                None => return self.go_direct("WebKit no longer takes a proxy for localhost"),
            };
        }
        let (trap, home) = (live.trap.clone(), live.home.clone());
        home.never(trap.port());
        let mut tries = Vec::new();
        for (kind, _) in PROFILES {
            let Some(profile) = self.profiles.get(&store(kind)) else { continue };
            let view = View::page(
                main,
                &Site { profile, script: None, teller: None, guard: None, own: None, may: Rc::new(|_| Ok(())), calls: false },
                Rc::new(|_| {}),
            );
            view.load(&format!("http://localhost:{}/", trap.port()));
            tries.push(view);
        }
        self.own.live = Some(live);
        let tries = Pinned::new(main, Box::leak(Box::new(RefCell::new(tries))));
        WORK.spawn(async move {
            let result = trap.result().await;
            on_main(move |main| {
                tries.get(main).borrow_mut().clear();
                home.never(0);
                on_app(|a| match result {
                    Ok(()) => {
                        a.reroute();
                        a.own_ready(Path::Gate);
                    }
                    Err(_) => a.go_direct("localhost goes around the proxy"),
                });
            });
        });
    }

    /// Pages of your own spaces are opened as macOS opens them. Rules inside WebKit still keep sites away from written-out addresses near home.
    fn go_direct(&mut self, why: &str) {
        eprintln!("Your own spaces do not use the proxy: {why}.");
        self.own.live = None;
        self.own.fence = None;
        for (kind, _) in PROFILES {
            let made = if self.lasting() { Profile::lasting(self.main, profile_id(&self.store.now.seed, &store(kind))) } else { Profile::passing(self.main) };
            self.profiles.insert(store(kind), made);
        }
        Fence::own(self.main, &self.folder.join("rules"), true, |fence| {
            let fence = fence.inspect_err(|e| eprintln!("The rules that protect your home network are missing: {e}")).ok();
            on_app(|a| {
                a.own.fence = fence;
                a.own_ready(Path::Direct);
            });
        });
    }

    fn own_ready(&mut self, how: Path) {
        self.own.how = how;
        for f in std::mem::take(&mut self.own.then) {
            f(self);
        }
        self.push();
    }

    /// A page of your own spaces.
    pub fn own_view(&self, tab: u32, kind: &'static str, said: Rc<dyn Fn(Said)>) -> Option<View> {
        Some(View::page(self.main, &self.own_site(tab, kind)?, said))
    }

    /// What such a page may do, and which logins it has. A phone counts as a tab of its own.
    pub fn own_site(&self, tab: u32, kind: &'static str) -> Option<Site<'_>> {
        let profile = self.profiles.get(&store(kind))?;
        let may = may(self.own.live.as_ref().map(|l| l.home.clone()), tab, kind, self.grants.clone());
        Some(Site {
            profile,
            script: None,
            teller: self.requests.teller(self.own_gate().is_some()),
            guard: None,
            own: self.own.fence.clone(),
            may,
            calls: self.store.now.exit.is_empty(),
        })
    }

    /// The gate of your own spaces, if they have one.
    pub fn own_gate(&self) -> Option<&Gate> {
        self.own.live.as_ref().map(|l| &l.gate)
    }

    pub fn own_reasons(&self) -> Arc<Mutex<HashMap<String, String>>> {
        self.own.reasons.clone()
    }

    /// Why an address cannot be reached by the way that is chosen, or the server that has to connect first.
    pub fn own_way(&self, url: &str) -> Result<Option<String>, String> {
        let exit = &self.store.now.exit;
        if exit.is_empty() || is_local(url) {
            return Ok(None);
        }
        if pages::near(url) > 0 {
            return Err(self.out_of_reach(url));
        }
        if self.own.how == Path::Direct {
            return Err(format!("Websites do not open yet: {NAME} could not send them through {exit}."));
        }
        Ok((!matches!(self.status_of(exit), "up" | "down")).then(|| exit.clone()))
    }

    fn out_of_reach(&self, url: &str) -> String {
        let host = short(&visible(&host_of(url)), 24);
        format!(
            "{host} is on your own network. Websites here open through {}, which cannot reach it. To open it, choose {} under “Open websites from” in the menu of this space.",
            self.store.now.exit,
            this_mac()
        )
    }

    /// The app is about to open an address in a tab of your own spaces.
    pub fn own_sends(&self, tab: u32, url: &str, how: &How) {
        if let Some(live) = &self.own.live {
            let itself = host_of(url);
            if let Ok(mut all) = self.own.reasons.lock() {
                all.remove(&pages::target(url));
            }
            live.home.sends(tab, url, if how.mine { None } else { Some(how.by.as_deref().unwrap_or(&itself)) });
        }
    }

    /// The page in this tab may save a file, from as close to home as it is itself.
    pub fn own_saves(&self, i: usize, url: &str) {
        let t = &self.tabs[i];
        if let Some(live) = self.own.live.as_ref().filter(|_| self.is_local(&t.space)) {
            live.home.leaves(Step { tab: t.id, url, by: By::Page(&host_of(&t.url)), get: true, frame: true });
        }
    }

    pub fn own_gone(&self, tab: u32) {
        if let Some(live) = &self.own.live {
            live.home.gone(tab);
        }
    }

    /// Why the proxy did not open it, for the place `host:port`.
    pub fn own_reason(&self, target: &str) -> Option<String> {
        self.own.reason(target)
    }

    // ---- where the pages of your own spaces leave from ----
    // Straight from this Mac, until you choose a server. From then on they go out through that server or not at all, also after a restart. Localhost stays this Mac's own.

    /// Something has to happen before this address can open: then it opens later by itself, or the tab says why not, and this gives the answer for now.
    pub fn own_waits(&mut self, i: usize, url: &str, how: &How) -> Option<Option<String>> {
        let id = self.tabs[i].id;
        let again = How { tab: Some(id), fresh: false, space: Some(self.tabs[i].space.clone()), mine: how.mine, by: how.by.clone() };
        if self.own.how == Path::Starting {
            self.on_its_way(i, url);
            let (reply, url) = (self.reply.take(), url.to_string());
            self.own.then.push(Box::new(move |a| {
                let error = if a.at(id).is_some() { a.open(&url, again) } else { None };
                answer(reply, &json!(error));
            }));
            return Some(None);
        }
        match self.own_way(url) {
            Ok(Some(_)) => {}
            Ok(None) => {
                self.reroute();
                return None;
            }
            Err(why) => {
                self.cannot(id, url, why);
                return Some(None);
            }
        }
        let exit = self.store.now.exit.clone();
        self.on_its_way(i, url);
        let (reply, url) = (self.reply.take(), url.to_string());
        let then: Then = Box::new(move |a, up| {
            answer(reply, &Value::Null);
            if a.at(id).is_none() {
                return;
            }
            match up {
                // You may have chosen something else in the meantime.
                Err(why) if a.store.now.exit == exit => {
                    a.cannot(id, &url, format!("Websites here open through {exit}, and it is not connected. {why}").trim().into());
                }
                _ => _ = a.open(&url, again),
            }
        });
        let exit = self.store.now.exit.clone();
        self.when_up(&exit, then);
        Some(None)
    }

    fn on_its_way(&mut self, i: usize, url: &str) {
        let t = &mut self.tabs[i];
        t.error = None;
        if t.here {
            url.clone_into(&mut t.going)
        } else {
            url.clone_into(&mut t.url)
        }
        if t.title.is_empty() {
            t.title = tools::address::pretty(url);
        }
        self.push();
    }

    fn cannot(&mut self, id: u32, url: &str, text: String) {
        let Some(t) = self.at(id).map(|i| &mut self.tabs[i]) else { return };
        if !t.here {
            url.clone_into(&mut t.url);
        }
        t.going.clear();
        t.error = Some((url.into(), text));
        self.push();
    }

    /// Sends websites the way that is chosen now. If that is another one, every connection there is ends.
    pub fn reroute(&mut self) {
        let exit = self.store.now.exit.clone();
        let there = (!exit.is_empty()).then(|| self.way_through(&exit)).flatten();
        let Some(live) = &self.own.live else { return };
        let now = if exit.is_empty() { None } else { Some((exit.clone(), there.as_ref().map_or(0, |t| t.0))) };
        if now == self.own.way {
            return;
        }
        live.home.leave(match there {
            _ if exit.is_empty() => Way::Open,
            Some((_, machine, names)) => Way::Through(machine, names),
            None => Way::Shut(format!("Websites here open through {exit}, and it is not connected.")),
        });
        live.gate.forget();
        live.proxies.iter().for_each(|(proxy, _)| proxy.cut());
        self.own.way = now;
    }

    /// The server is connected, or not any more.
    pub fn turned(&mut self, name: &str) {
        if self.store.now.exit != name {
            return;
        }
        self.reroute();
        match self.status_of(name) {
            "up" => self.own.was_out = true,
            "idle" | "failed" if std::mem::take(&mut self.own.was_out) => {
                self.warn(&format!("{name} is not connected, so websites do not open in your own spaces."), true);
            }
            _ => {}
        }
    }

    /// Stays until you have read it.
    fn warn(&self, text: &str, back: bool) {
        let action = back.then(|| json!({ "label": format!("Use {}", this_mac()), "act": "exit", "data": "" }));
        self.tell("toast", &json!({ "text": text, "action": action, "stay": true }));
    }

    /// Chooses the server your own spaces leave through, or '' for this Mac. It has to answer first: until then nothing changes.
    fn choose_exit(&mut self, name: &str) {
        self.own.choosing += 1;
        let (mine, name, was) = (self.own.choosing, name.to_string(), self.store.now.exit.clone());
        if name == was || (!name.is_empty() && self.is_local(&name)) {
            return;
        }
        if name.is_empty() || self.status_of(&name) == "up" {
            return self.leave_through(&name);
        }
        self.toast(&format!("Connecting to {name}…"), None);
        let to = name.clone();
        self.when_up(
            &name,
            Box::new(move |a, up| match up {
                _ if a.own.choosing != mine => {}
                Ok(()) => a.leave_through(&to),
                Err(why) => {
                    let was = if was.is_empty() { this_mac() } else { was };
                    a.warn(format!("{to} did not connect, so websites still open from {was}. {why}").trim(), false);
                }
            }),
        );
    }

    fn leave_through(&mut self, name: &str) {
        name.clone_into(&mut self.store.now.exit);
        self.own.was_out = !name.is_empty();
        self.keep();
        // Calls would not go through the server, so pages lose them the next time they are loaded.
        let mine = self.tabs.iter().filter(|t| self.is_local(&t.space)).filter_map(|t| t.view.as_ref());
        mine.chain(self.phones.iter().filter(|p| self.is_local(&p.space)).filter_map(|p| p.page.as_ref())).for_each(|v| v.calls(name.is_empty()));
        self.home_rev += 1;
        self.reroute();
        self.push();
        if !name.is_empty() && self.own.how == Path::Direct {
            return self.warn(&format!("Websites do not open yet: {NAME} could not send them through {name}."), true);
        }
        let open = !name.is_empty() && self.tabs.iter().any(|t| self.is_local(&t.space) && t.view.is_some() && !is_local(&t.url));
        let (from, more) = (if name.is_empty() { this_mac() } else { name.into() }, if open { " Reload open tabs to end running calls too." } else { "" });
        self.toast(&format!("Websites in your own spaces now open from {from}.{more}"), open.then(|| json!({ "label": "Reload tabs", "act": "renew" })));
    }

    /// What a site sees of this space, in a few words.
    pub fn route(&self) -> Value {
        let say = |text: String, hint: String| json!({ "text": text, "hint": hint });
        if !self.is_local(&self.space) {
            return say("Through the server".into(), "Websites opened here see the address of the server.".into());
        }
        let exit = &self.store.now.exit;
        if exit.is_empty() {
            return say(format!("From {}", this_mac()), format!("Websites opened here see the address of {}.", this_mac()));
        }
        let name = short(&visible(exit), 40);
        let text = match self.status_of(exit) {
            "up" => return say(format!("Through {name}"), format!("Websites opened here see the address of {name}.")),
            "connecting" => format!("Connecting to {name}"),
            "down" => format!("Reconnecting to {name}"),
            _ => format!("Not connected to {name}"),
        };
        say(text, format!("Websites open here only through {name}."))
    }

    pub fn act_on_exit(&mut self, kind: &str, d: &Value) -> bool {
        match kind {
            "exit" => self.choose_exit(d.as_str().unwrap_or_default()),
            "renew" => {
                let mine = |t: &&crate::app::Tab| self.is_local(&t.space) && (t.view.is_some() || t.error.is_some()) && !is_local(&t.url);
                let all: Vec<(u32, Option<String>)> = self.tabs.iter().filter(mine).map(|t| (t.id, t.error.as_ref().map(|e| e.0.clone()))).collect();
                for (id, failed) in all {
                    match failed {
                        Some(url) => _ = self.open(&url, How { tab: Some(id), space: self.at(id).map(|i| self.tabs[i].space.clone()), ..How::default() }),
                        None => self.at(id).and_then(|i| self.tabs[i].view.as_ref()).into_iter().for_each(|v| v.reload(false)),
                    }
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_when_this_mac_uses_a_proxy() {
        assert!(!is_on("<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n  }\n  FTPPassive : 1\n  HTTPEnable : 0\n}"));
        assert!(is_on("<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 8080\n}"));
        assert!(is_on("<dictionary> {\n  ProxyAutoConfigEnable : 1\n}"));
    }

    #[test]
    fn a_page_may_send_a_tab_back_where_it_was() {
        let home = Arc::new(Home::new(Arc::new(Names), true));
        let (web, dev) = (may(Some(home.clone()), 1, "web", Arc::default()), may(Some(home.clone()), 1, "dev", Arc::new(Grants::new([3000]))));
        let to = |address, by| Trip { address, by, get: true, ..Trip::default() };
        assert_eq!(web(&to("http://192.168.1.1/", "a.example")), Err(No::Closer));
        assert_eq!(web(&to("https://a.example/", "192.168.1.1")), Ok(()));
        assert_eq!(web(&to("http://localhost:3000/", "a.example")), Err(No::Closer), "never behind the other logins");
        assert_eq!(dev(&to("http://localhost:3000/", "a.example")), Ok(()));
        assert_eq!(dev(&to("http://localhost:4000/", "a.example")), Err(No::Closer));
        assert_eq!(dev(&Trip { sent: true, ..to("http://localhost:4000/", "") }), Ok(()));
        assert_eq!(web(&Trip { frame: true, ..to("https://localhost:4000/", "a.example") }), Err(No::Closer));
        assert_eq!(web(&Trip { frame: true, ..to("about:srcdoc", "a.example") }), Ok(()));
        assert_eq!(web(&Trip { window: true, ..to("https://b.example/", "a.example") }), Err(No::Unasked));
    }
}
