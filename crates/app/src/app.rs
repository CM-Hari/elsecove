//! The spaces and tabs of the app, and what the screens show of them. Everything here runs on the main thread.
use crate::phone::Phone;
use crate::saved::{HERE, Kept, Store, THIS};
use crate::terminal::Terminal;
use crate::{
    addon::{AddOn, Extra},
    ai::{Ai, Mark},
    facts::{Known, Rhythm},
    film::Film,
    history::{self, History},
    notes::Notes,
    own::Mine,
    pages::{self, Find, Notice},
    pick::Pick,
    question::{Asked, Desk},
    requests::Requests,
    screens,
    server::{Server, WORK},
};
use engine::{Fence, Happened, Layer, Look, Main, Own, Place, Profile, Reply, Tools, View, Window, later, on_main, soon};
use gate::Grants;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use tools::{
    address::{is_local, is_search, may_suggest, port_of, pretty, site, to_url},
    search::{PATIENCE, encode, engine, suggest_url, suggestions},
    tell::{short, visible},
};

// These must match ui/style.css and ui/ui.js. Collapsed, the sidebar is a STRIP of icons and the address moves to a bar of height TOP. HEAD is the row of buttons on top of the panel.
const GAP: f64 = 8.;
const BAR: f64 = 44.;
const STRIP: f64 = 56.;
const TOP: f64 = 48.;
const HEAD: f64 = 40.;
pub const HUES: [f64; 8] = [172., 240., 75., 140., 210., 55., 110., 265.];
/// The state is sent at most this often.
const PAUSE: Duration = Duration::from_millis(30);

#[derive(Default)]
pub struct Tab {
    pub id: u32,
    pub space: String,
    pub kind: &'static str,
    pub fav: Option<String>,
    /// Where a pinned tab belongs.
    pub base: String,
    pub base_title: String,
    pub url: String,
    pub title: String,
    pub icon: String,
    pub ok: bool,
    pub view: Option<View>,
    /// Its developer tools, and whether they can be seen already.
    pub dev: Option<Tools>,
    pub live: bool,
    /// They look at its phone instead of the page itself.
    pub aim: bool,
    pub profile: &'static str,
    pub error: Option<(String, String)>,
    /// The site that is on its way, while the page you see is still the old one.
    pub going: String,
    /// A page has come. Until then the tab shows the address it was sent to.
    pub here: bool,
    pub notice: Option<Notice>,
    pub find: Option<Find>,
    /// The place of the icon in the page's own list, so that an earlier one wins.
    pub icon_nth: usize,
    /// How many files this page has saved, and whether it may save as many as it likes.
    pub saves: u32,
    pub many: bool,
    pub ai: Mark,
}

impl Tab {
    pub fn sleep(&mut self) {
        self.shut_tools();
        self.view = None;
        self.error = None;
        self.notice = None;
        self.find = None;
        self.here = false;
        self.going.clear();
    }

    fn shut_tools(&mut self) {
        self.dev = None;
        self.live = false;
    }

    fn kept(&self) -> Kept {
        let pin = self.kind == "pin";
        Kept {
            ok: self.ok,
            url: if pin { self.base.clone() } else { self.url.clone() },
            title: if pin && !self.base_title.is_empty() { self.base_title.clone() } else { self.title.clone() },
            icon: self.icon.clone(),
        }
    }

    fn state(&self) -> Value {
        let same = |a: &str, b: &str| a.split('#').next().map(|s| s.trim_end_matches('/')) == b.split('#').next().map(|s| s.trim_end_matches('/'));
        let shown = pretty(&self.url);
        let title = [&self.title, &shown].into_iter().find(|t| !t.is_empty()).map_or("New tab", |t| t);
        json!({
            "id": self.id, "space": self.space, "kind": self.kind, "fav": self.fav, "asleep": self.view.is_none(),
            "moved": !self.base.is_empty() && self.view.is_some() && !same(&self.url, &self.base),
            "title": title, "url": self.url, "shown": shown, "site": site(&self.url), "secure": self.url.starts_with("https:"), "local": is_local(&self.url),
            "find": self.find.as_ref().map(Find::state), "icon": self.icon, "loading": self.view.as_ref().is_some_and(View::loading), "going": short(&visible(&site(&self.going)), 24),
            "error": self.error.as_ref().map(|(url, text)| json!({ "url": url, "text": text })), "notice": self.notice.as_ref().map(Notice::state), "ai": self.ai.on, "phone": "", "tools": "page",
            "back": self.view.as_ref().is_some_and(View::can_back), "forward": self.view.as_ref().is_some_and(View::can_forward),
        })
    }
}

#[derive(Default)]
pub struct How {
    /// Only for an address the person chose where they could read it. That opens a new port, everything else has to ask.
    pub mine: bool,
    pub tab: Option<u32>,
    pub fresh: bool,
    pub space: Option<String>,
    /// The host of the page that chose the address. Without it the address speaks for itself.
    pub by: Option<String>,
}

pub struct App {
    pub main: Main,
    pub window: Window,
    pub ui: View,
    pub store: Store,
    pub history: History,
    pub notes: Notes,
    pub ai: Ai,
    pub pick: Pick,
    /// The ports of this Mac that websites may open. All own spaces share them.
    pub grants: Arc<Grants>,
    pub flushing: bool,
    pub folder: PathBuf,
    pub servers: IndexMap<String, Server>,
    pub known: HashMap<String, Known>,
    pub requests: Requests,
    pub rhythm: Rhythm,
    /// Keeps pages of servers away from this Mac's own localhost. Without it none is opened.
    pub fence: Option<Fence>,
    pub desk: Option<Desk>,
    pub asks: Vec<Asked>,
    /// Where the answer to the current action goes. An action that has to wait takes it along.
    pub reply: Option<Reply>,
    pub waiting: HashMap<u32, Reply>,
    /// Shows an element in the developer tools, once they are open.
    pub inspect: Option<Rc<dyn Fn(Main)>>,
    pub shells: Terminal,
    /// How much of the window the panel takes now. 0 when it is closed.
    pub dock_size: f64,
    pub dock_live: bool,
    pub tabs: Vec<Tab>,
    /// The open tab in each space, or nothing for its start page.
    pub front: HashMap<String, u32>,
    pub space: String,
    pub closed: Vec<Vec<(String, &'static str, Kept)>>,
    /// The stores of websites that are in use. A test keeps nothing on disk.
    pub profiles: HashMap<String, Profile>,
    pub own: Mine,
    pub passing: bool,
    pub next: u32,
    pub raised: bool,
    /// The welcome is open, and the keys of the menu bar belong to it.
    pub welcoming: bool,
    pub film: Option<Film>,
    pub full: bool,
    /// The screens are there and listening.
    pub ready: bool,
    pub home_rev: u32,
    pub queued: bool,
    pub sent: Option<Instant>,
    pub saving: bool,
    /// The phone windows, one for a tab at most.
    pub phones: Vec<Phone>,
    /// What lies on top now, so that views are only put in order again when it changes.
    pub order: Option<(Option<usize>, Option<usize>, bool)>,
    pub extra: Option<Extra>,
    /// You said yes to losing what is not saved.
    pub sure: bool,
    /// The button that a test takes when it is asked something.
    pub choice: usize,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

/// Everything that happens comes in here, one thing at a time.
pub fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut a) => a.as_mut().map(f),
        Err(_) => {
            eprintln!("Something came in while something else was still going on, and was left out.");
            None
        }
    })
}

/// The same, when there is nothing to give back.
pub fn on_app(f: impl FnOnce(&mut App)) {
    with(f);
}

/// An answer to the screens. They tell nothing, null and an empty text apart.
pub type Answer = Option<Value>;

impl App {
    /// `usual` says that the folder is the one where the app always keeps its settings.
    pub fn start(main: Main, folder: &Path, usual: bool, show: bool, add_on: Option<Box<dyn AddOn>>) {
        #[cfg(not(target_os = "macos"))]
        engine::keep_in(main, folder.join("pages"));
        let extra = add_on.and_then(Extra::new);
        let look = Look { title: screens::NAME, width: 1320., height: 860., least: (760., 500.), buttons: (18., 18.) };
        let window = Window::new(main, &look, Rc::new(|what| on_app(|a| a.happened(what))));
        let store = Store::open(folder);
        let welcoming = show && store.now.welcome;
        #[cfg(not(target_os = "macos"))]
        window.night(welcoming);
        let ui = View::own(
            main,
            Own {
                host: "ui",
                script: Cow::Owned(screens::script("ui")),
                files: Rc::new(move |path| screens::file("ui", path).map(|f| if welcoming && path == "index.html" { screens::at_night(f) } else { f })),
                beside: extra.as_ref().map(Extra::pictures),
                frame: None,
                heard: Rc::new(heard),
            },
        );
        window.add(&ui);
        let mut app = Self {
            main,
            window,
            ui,
            welcoming,
            film: None,
            store,
            history: History::open(folder),
            notes: Notes::open(folder),
            ai: Ai::default(),
            pick: Pick::default(),
            grants: Arc::default(),
            flushing: false,
            folder: folder.into(),
            servers: IndexMap::new(),
            known: HashMap::new(),
            requests: Requests::default(),
            rhythm: Rhythm::default(),
            fence: None,
            desk: Desk::open().inspect_err(|e| eprintln!("ssh cannot ask questions: {e}")).ok(),
            asks: Vec::new(),
            reply: None,
            waiting: HashMap::new(),
            inspect: None,
            shells: Terminal::default(),
            dock_size: 0.,
            dock_live: false,
            tabs: Vec::new(),
            front: HashMap::new(),
            space: HERE.into(), // always starts on this computer; servers are one click away and connect only when asked
            closed: Vec::new(),
            profiles: HashMap::new(),
            own: Mine::default(),
            passing: !show,
            next: 1,
            raised: false,
            full: false,
            ready: false,
            home_rev: 0,
            queued: false,
            sent: None,
            saving: false,
            phones: Vec::new(),
            order: None,
            extra,
            sure: false,
            choice: 0,
        };
        Fence::build(main, &folder.join("rules"), |fence| match fence {
            Ok(fence) => on_app(|a| a.fence = Some(fence)),
            Err(why) => eprintln!("The rules that protect {THIS}'s localhost are missing: {why}"),
        });
        app.listen_for_tools(folder, usual);
        app.wake_all();
        app.refresh(HERE);
        App::keep_looking();
        engine::on_leaving(main, || on_app(App::end));
        // Without this it would take ssh a while to notice that the connection did not survive the sleep.
        engine::on_waking(main, || {
            on_app(|a| {
                for link in a.servers.values().filter_map(|s| s.link.clone()) {
                    WORK.spawn(async move { link.check().await });
                }
            });
        });
        WORK.spawn(stopped());
        if app.store.now.dock.open && app.store.now.dock.pane == "term" {
            app.show_terminal(true, false);
        }
        app.layout();
        crate::menu::set(main, app.extra.as_ref().map(|x| &x.about));
        engine::on_quitting(main, || with(App::may_end).unwrap_or(true));
        if show {
            if !(app.welcoming && app.play()) {
                app.window.show();
            }
        } else {
            app.ui.awake(true);
            app.window.show_aside();
        }
        app.start_own();
        APP.set(Some(app));
    }

    fn happened(&mut self, what: Happened) {
        match what {
            Happened::Resized => {
                self.window.settle();
                self.layout();
            }
            Happened::Full(yes) => {
                self.full = yes;
                self.push();
            }
            Happened::Focused => self.tab_used(),
            Happened::Blurred => self.level_soon(),
            Happened::Moved => {}
            // It stays until the app ends, because there may be something to ask first.
            Happened::Closed => self.leave(),
        }
    }

    // ---- tabs ----
    pub fn new_tab(&mut self, space: &str, kind: &'static str) -> usize {
        let tab = Tab { id: self.next, space: space.into(), kind, ..Tab::default() };
        self.next += 1;
        self.tabs.insert(0, tab);
        0
    }

    fn wake_all(&mut self) {
        for space in self.store.now.order.clone() {
            let Some(kept) = self.store.now.spaces.get(&space).cloned() else { continue };
            for (kind, list) in [("today", kept.tabs), ("pin", kept.pins)] {
                for k in list.iter().rev().filter(|k| k.url.starts_with("http:") || k.url.starts_with("https:")) {
                    self.wake(&space, kind, k);
                }
            }
        }
    }

    pub fn wake(&mut self, space: &str, kind: &'static str, k: &Kept) -> u32 {
        let i = self.new_tab(space, kind);
        let t = &mut self.tabs[i];
        (t.url, t.title, t.base_title, t.icon, t.ok) = (k.url.clone(), k.title.clone(), k.title.clone(), k.icon.clone(), k.ok);
        if kind == "pin" {
            t.base.clone_from(&k.url);
        }
        t.id
    }

    pub fn at(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn current(&self) -> Option<usize> {
        self.front.get(&self.space).and_then(|&id| self.at(id))
    }

    /// The tabs of a space in the order the sidebar shows them.
    pub fn in_space(&self, space: &str) -> Vec<usize> {
        ["fav", "pin", "today"].iter().flat_map(|k| (0..self.tabs.len()).filter(move |&i| self.tabs[i].space == space && self.tabs[i].kind == *k)).collect()
    }

    /// Returns why it could not be opened, or nothing.
    pub fn open(&mut self, url: &str, how: How) -> Option<String> {
        let space = how.space.clone().unwrap_or_else(|| self.space.clone());
        let i = match how.tab.and_then(|id| self.at(id)).or_else(|| self.current().filter(|&i| self.tabs[i].space == space)).filter(|_| !how.fresh) {
            Some(i) => i,
            None => {
                let i = self.new_tab(&space, "today");
                self.space.clone_from(&space);
                self.front.insert(space.clone(), self.tabs[i].id);
                i
            }
        };
        let id = self.tabs[i].id;
        self.phone_typed(id, url);
        if !matches!(self.status_of(&space), "up" | "down") {
            let t = &mut self.tabs[i];
            url.clone_into(&mut t.url);
            if t.title.is_empty() {
                t.title = pretty(url);
            }
            self.push();
            return self.open_later(&space, url, How { tab: Some(id), fresh: false, space: Some(space.clone()), mine: how.mine, by: how.by });
        }
        if self.is_local(&space)
            && let Some(wait) = self.own_waits(i, url, &how)
        {
            return wait;
        }
        let profile = if is_local(url) { "dev" } else { "web" };
        if let Some(port) = port_of(url).filter(|_| is_local(url) && (how.mine || self.tabs[i].ok)) {
            self.grants_of(&space).allow(port);
        }
        if self.tabs[i].view.is_none() || self.tabs[i].profile != profile {
            // A page cannot change its profile, so it gets a new view.
            let said = Rc::new(move |s| on_app(|a| a.said(id, s)));
            let view = if self.is_local(&space) {
                match self.own_view(id, profile, said) {
                    Some(view) => view,
                    None => return Some("The page could not be opened.".into()),
                }
            } else {
                match self.site(&space, profile) {
                    Some(site) => View::page(self.main, &site, said),
                    None => return Some("The server is not connected.".into()),
                }
            };
            view.round(10.);
            view.awake(self.passing);
            self.window.add(&view);
            self.order = None;
            self.tabs[i].shut_tools();
            self.tabs[i].view = Some(view);
            self.tabs[i].here = false;
        }
        if self.is_local(&space) {
            self.own_sends(id, url, &how);
        }
        let t = &mut self.tabs[i];
        t.profile = profile;
        t.error = None;
        // The address bar names the page you see. What is on its way is shown apart, or a page could stand under the address of another one that never arrives.
        if t.here {
            url.clone_into(&mut t.going);
        } else {
            url.clone_into(&mut t.url);
            if t.title.is_empty() {
                t.title = pretty(url);
            }
        }
        if let Some(view) = &t.view {
            view.load(url);
        }
        self.layout();
        if !self.raised && self.current() == Some(i) {
            self.focus();
        }
        self.push();
        None
    }

    pub fn select(&mut self, id: u32) {
        let Some(i) = self.at(id) else { return };
        self.space.clone_from(&self.tabs[i].space);
        self.front.insert(self.space.clone(), id);
        if self.tabs[i].view.is_none() && !self.tabs[i].url.is_empty() {
            let url = self.tabs[i].url.clone();
            self.open(&url, How { tab: Some(id), ..How::default() });
        } else {
            self.layout();
            self.focus();
        }
        self.push();
    }

    pub fn close(&mut self, id: u32, quiet: bool) {
        let Some(i) = self.at(id) else { return };
        let space = self.tabs[i].space.clone();
        let peers = self.in_space(&space);
        let mine = peers.iter().position(|&p| p == i).unwrap_or(0);
        let next = peers[mine + 1..].iter().chain(peers[..mine].iter().rev()).find(|&&p| self.tabs[p].view.is_some()).map(|&p| self.tabs[p].id);
        let t = &mut self.tabs[i];
        if !t.url.is_empty() && !quiet {
            self.closed.push(vec![(space.clone(), if t.kind == "pin" { "pin" } else { "today" }, t.kept())]);
        }
        if t.kind == "pin" && t.view.is_some() {
            t.sleep(); // a pinned tab goes back to sleep
            t.url.clone_from(&t.base);
            if !t.base_title.is_empty() {
                t.title.clone_from(&t.base_title);
            }
        } else {
            self.tabs.remove(i);
        }
        self.order = None;
        self.own_gone(id);
        if self.front.get(&space) == Some(&id) {
            match next {
                Some(n) => self.front.insert(space, n),
                None => self.front.remove(&space),
            };
        }
        self.push();
    }

    fn reopen(&mut self) {
        let Some(group) = self.closed.pop() else { return self.toast("No closed tabs to reopen", None) };
        let mut back = Vec::new();
        for (space, kind, k) in group.iter().rev().filter(|g| self.store.now.order.contains(&g.0)).cloned().collect::<Vec<_>>() {
            let there = self.tabs.iter().find(|t| kind == "pin" && t.kind == "pin" && t.space == space && t.base == k.url).map(|t| t.id);
            back.push(there.unwrap_or_else(|| self.wake(&space, kind, &k)));
        }
        if let [only] = back[..] { self.select(only) } else { self.push() }
    }

    pub fn move_tab(&mut self, d: &Value) {
        let (id, before) = (d["id"].as_u64().map(|n| n as u32), d["before"].as_u64().map(|n| n as u32));
        let (Some(i), Some(kind)) = (id.and_then(|id| self.at(id)), ["pin", "today", "fav"].into_iter().find(|k| d["kind"] == *k)) else { return };
        if id == before {
            return;
        }
        let t = &mut self.tabs[i];
        match kind {
            "fav" => {
                let favs = &mut self.store.now.favs;
                if favs.len() < 12 && !favs.iter().any(|f| f.url == t.url) {
                    favs.push(crate::saved::Fav { url: t.url.clone(), title: t.title.clone(), icon: t.icon.clone() });
                }
                t.fav = Some(t.url.clone());
                t.base.clear();
            }
            "pin" => {
                if t.kind != "pin" {
                    t.base.clone_from(&t.url);
                    t.base_title.clone_from(&t.title);
                }
                t.fav = None;
            }
            _ => {
                t.base.clear();
                t.fav = None;
            }
        }
        t.kind = kind;
        let t = self.tabs.remove(i);
        let to = before.and_then(|b| self.at(b)).unwrap_or(self.tabs.len());
        self.tabs.insert(to, t);
        self.push();
    }

    pub fn pin(&mut self, id: Option<u32>) {
        let Some(i) = id.map_or_else(|| self.current(), |id| self.at(id)).filter(|&i| !self.tabs[i].url.is_empty()) else { return };
        let (id, was) = (self.tabs[i].id, self.tabs[i].kind == "pin");
        let first = self.in_space(&self.tabs[i].space).into_iter().find(|&p| p != i && self.tabs[p].kind == "today").map(|p| self.tabs[p].id);
        self.move_tab(&if was { json!({ "id": id, "kind": "today", "before": first }) } else { json!({ "id": id, "kind": "pin" }) });
        self.toast(if was { "Tab unpinned" } else { "Tab pinned" }, None);
    }

    pub fn focus(&self) {
        if self.focus_pick() {
            return;
        }
        match self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            Some(view) => self.window.focus(view),
            None => self.window.focus(self.extra_view().unwrap_or(&self.ui)),
        }
    }

    // ---- the menu bar ----
    /// A choice from the menu bar, or its key.
    pub fn chosen(&mut self, kind: &str, data: &Value) {
        if let Err(why) = self.act(kind, data) {
            eprintln!("{kind}: {why}");
            self.toast("This part is not in the Rust version yet.", None);
        }
    }

    /// Opens the command bar, for a new tab or for the address of this one.
    pub fn command(&mut self, fresh: bool) {
        if self.phone_in_front().is_some() {
            self.bring(None);
        }
        // In front of the page first, or it would open behind it.
        self.raised = true;
        self.layout();
        self.window.focus(&self.ui);
        let text = self.current().filter(|_| !fresh).map_or("", |i| &self.tabs[i].url);
        self.tell("command", &json!({ "fresh": fresh, "text": text }));
    }

    /// Goes round the tabs of this space. Of the favourites and pinned ones only those that are awake count.
    pub fn step_tab(&mut self, by: isize) {
        let list: Vec<usize> = self.in_space(&self.space).into_iter().filter(|&i| self.tabs[i].kind == "today" || self.tabs[i].view.is_some()).collect();
        if let Some(i) = around(list.len(), self.current().and_then(|c| list.iter().position(|&i| i == c)), by) {
            self.select(self.tabs[list[i]].id);
        }
    }

    /// Tab 1 to 8 of the list, and 9 for the last one. Favourites do not count.
    pub fn nth_tab(&mut self, n: usize) {
        let list: Vec<usize> = self.in_space(&self.space).into_iter().filter(|&i| self.tabs[i].kind != "fav").collect();
        if let Some(&i) = if n == 9 { list.last() } else { list.get(n - 1) } {
            self.select(self.tabs[i].id);
        }
    }

    pub fn close_front(&mut self) {
        if let Some(i) = self.phone_in_front() {
            return self.shut_phone(self.phones[i].id);
        }
        if let Some(i) = self.current() {
            self.close(self.tabs[i].id, false);
        }
    }

    pub fn step_space(&mut self, by: isize) {
        let order = &self.store.now.order;
        if let Some(i) = around(order.len(), order.iter().position(|n| *n == self.space), by) {
            self.nth_space(i + 1);
        }
    }

    pub fn nth_space(&mut self, n: usize) {
        if let Some(name) = self.store.now.order.get(n - 1).cloned() {
            self.chosen("space", &json!(name));
        }
    }

    pub fn zoom(&mut self, by: Option<f64>) {
        if let Some(i) = self.phone_in_front() {
            return self.zoom_phone(i, by);
        }
        if let Some(view) = self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            view.zoom(by);
        }
    }

    pub fn reload_all(&self) {
        if let Some(view) = self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            view.reload(true);
        }
    }

    pub fn leave(&mut self) {
        soon(self.main, engine::quit);
    }

    /// The last thing that happens, however the app is ended.
    fn end(&mut self) {
        self.end_extra();
        self.film = None;
        self.phones.clear();
        self.keep();
        self.history.flush();
        self.shells.stop();
        self.stop_listening();
        self.servers.clear();
        self.desk = None;
        link::end_all();
    }

    // ---- drawing ----
    /// The interface normally sits under the page. Raising it lets the command bar, a dialog or a small card float over a live page.
    pub fn layout(&mut self) {
        let (w, h) = self.window.size();
        self.window.place(&self.ui, Place { x: 0., y: 0., width: w, height: h });
        let s = &self.store.now;
        let (x, y) = if s.side { (s.width, GAP) } else { (STRIP, TOP) };
        let asked = !self.prompted().is_null()
            || !self.picking().is_empty()
            || self.current().is_some_and(|i| self.tabs[i].notice.is_some() || self.tabs[i].find.is_some());
        let bar = if asked { BAR + GAP } else { 0. };
        let wide = self.extra_fills();
        let (y, d) = (y + bar, &s.dock);
        let open = d.open && !wide;
        let (room_w, room_h, low) = (w - x - GAP, h - y - GAP, d.side != "right");
        let size = match (open, low) {
            (false, _) => 0.,
            (true, true) => d.tall.min(room_h - 120.).max(140.),
            (true, false) => d.wide.min(room_w - 240.).max(200.),
        };
        let (across, down) = if low {
            (0., size)
        } else if size > 0. {
            (size + GAP, 0.)
        } else {
            (0., 0.)
        };
        let place = Place { x, y, width: (room_w - across).max(50.), height: (room_h - down).max(50.) };
        let current = self.current();
        let subject = self.subject();
        let seen = |id: u32, live: bool, failed: bool| open && d.pane == "dev" && live && !failed && Some(id) == subject;
        let tools: Vec<(&Tools, bool)> = (self.tabs.iter().filter_map(|t| Some((t.dev.as_ref()?, seen(t.id, t.live, t.error.is_some())))))
            .chain(self.phones.iter().filter_map(|p| Some((p.dev.as_ref()?, seen(p.id, p.live, p.failed())))))
            .collect();
        let term = self.shells.view.as_ref().filter(|_| open && d.pane == "term");
        let inner = term.map(|v| v as &dyn Layer).or_else(|| tools.iter().find(|t| t.1).map(|t| t.0 as &dyn Layer));
        if let Some(view) = &self.shells.view {
            view.hide(term.is_none());
        }
        for (tools, seen) in &tools {
            tools.hide(!seen);
        }
        if let Some(view) = inner {
            let at = if low {
                Place { x, y: h - GAP - size + HEAD, width: room_w, height: size - HEAD }
            } else {
                Place { x: w - GAP - size, y: y + HEAD, width: size, height: room_h - HEAD }
            };
            self.window.place(view, at);
        }
        let mut page = None;
        for (i, t) in self.tabs.iter().enumerate() {
            let Some(view) = &t.view else { continue };
            let show = current == Some(i) && t.error.is_none();
            if show {
                self.window.place(view, place);
                page = Some(view as &dyn Layer);
            }
            view.hide(!show);
        }
        self.dock_size = size;
        self.dock_live = inner.is_some();
        page = page.or(self.extra_view().map(|v| v as &dyn Layer));
        // From the back to the front. Views are only put in order when it changes, or they would flicker and lose the keyboard.
        // What ssh asks has to be seen as well.
        let front = self.raised || !self.asks.is_empty();
        let order = (page.map(|v| v.id()), inner.map(|v| v.id()), front);
        if self.order != Some(order) {
            for view in [inner, page, front.then_some(&self.ui as &dyn Layer)].into_iter().flatten() {
                self.window.add(view);
            }
            self.order = Some(order);
        }
        self.place_extra(if wide { Place { x: 0., y: 0., width: w, height: h } } else { place }, wide);
    }

    /// The page that the developer tools look at: the one in front, or the one on its phone.
    pub fn subject(&self) -> Option<u32> {
        let t = &self.tabs[self.current()?];
        Some(self.phone_of(t.id).filter(|_| t.aim).map_or(t.id, |i| self.phones[i].id))
    }

    /// Lets the developer tools of a tab look at the page in it, or at its phone.
    pub fn aim(&mut self, id: u32) {
        let (tab, phone) = self.phone_at(id).map_or((id, false), |i| (self.phones[i].twin, true));
        if let Some(i) = self.at(tab) {
            self.tabs[i].aim = phone;
        }
        self.push();
    }

    /// The page of the window you are using: a phone's, or the one in front.
    pub fn used_page(&self) -> Option<u32> {
        self.phone_in_front().map(|i| self.phones[i].id).or_else(|| self.current().map(|i| self.tabs[i].id))
    }

    /// The developer tools for the page you are using. They close if they show it already.
    pub fn tools_in_front(&mut self) {
        let was = self.subject();
        if let Some(id) = self.used_page() {
            self.aim(id);
        }
        let stay = self.store.now.dock.open && self.subject() != was;
        self.chosen("pane", &json!({ "name": "dev", "stay": stay }));
    }

    /// The tools of a page, and whether they can be seen already.
    fn tools_of(&mut self, id: u32) -> Option<(&mut Option<Tools>, &mut bool)> {
        if let Some(i) = self.at(id) {
            let t = &mut self.tabs[i];
            return Some((&mut t.dev, &mut t.live));
        }
        let p = self.phone_at(id).map(|i| &mut self.phones[i])?;
        Some((&mut p.dev, &mut p.live))
    }

    /// Opens the developer tools of that page, if the panel is there to show them.
    fn open_tools(&mut self) {
        let dock = &self.store.now.dock;
        let Some(id) = self.subject().filter(|_| dock.open && dock.pane == "dev") else { return };
        if self.tools_of(id).is_none_or(|(dev, _)| dev.is_some()) {
            return;
        }
        let page = self.acting(id).filter(|t| t.error.is_none() && !t.url.is_empty());
        let Some(tools) = page.and_then(|t| t.view).and_then(|v| v.tools(self.main)) else { return };
        tools.round(10.);
        if let Some((dev, _)) = self.tools_of(id) {
            *dev = Some(tools);
        }
        self.wait_for_tools(id, 60);
    }

    /// WebKit gives no word when they are there, so this looks until they are.
    fn wait_for_tools(&mut self, id: u32, left: u32) {
        let main = self.main;
        if let Some((Some(tools), false)) = self.tools_of(id).map(|(dev, live)| (dev, *live)) {
            // The answer can come at once, while this is still going on.
            tools.ready(move |yes| soon(main, move |_| on_app(|a| a.tools_are(id, yes, left))));
        }
    }

    fn tools_are(&mut self, id: u32, ready: bool, left: u32) {
        let Some((Some(_), live)) = self.tools_of(id) else { return };
        if ready {
            *live = true;
            // They opened in the window of their page.
            if let Some(tools) = self.open_tools_of(id) {
                self.window.add(tools);
            }
            self.order = None;
            self.push();
        } else if left > 0 {
            later(Duration::from_millis(50), move |_| on_app(|a| a.wait_for_tools(id, left - 1)));
        }
    }

    /// Draws what changed, soon. Many changes in one go become one.
    pub fn push(&mut self) {
        if self.queued {
            return;
        }
        self.queued = true;
        match self.sent.map(|s| PAUSE.saturating_sub(s.elapsed())).filter(|w| !w.is_zero()) {
            None => soon(self.main, |_| on_app(App::draw)),
            Some(wait) => later(wait, |_| on_app(App::draw)),
        }
    }

    /// Before something is told that needs the new state.
    pub fn draw_now(&mut self) {
        self.draw();
    }

    fn draw(&mut self) {
        self.queued = false;
        self.sent = Some(Instant::now());
        self.open_tools();
        self.follow_pick();
        self.layout();
        self.watch_machine();
        self.draw_phones();
        let state = self.state();
        if self.ready {
            self.ui.script(&format!("hear.state({state})"));
        }
        let label = self.label(&self.space);
        self.window.set_title(&match self.current() {
            Some(i) => format!("{} in {label}", self.tabs[i].state()["title"].as_str().unwrap_or_default()),
            None if self.on_extra() => format!("{} of {label}", self.extra.as_ref().map_or("", |x| &x.about.name)),
            None => label,
        });
        if !self.saving {
            self.saving = true;
            later(Duration::from_millis(1200), |_| on_app(App::keep));
        }
    }

    pub fn tell(&self, name: &str, data: &Value) {
        if self.ready {
            self.ui.script(&format!("hear.event({},{data})", json!(name)));
        }
    }

    pub fn toast(&self, text: &str, action: Option<Value>) {
        self.tell("toast", &action.map_or_else(|| json!({ "text": text }), |a| json!({ "text": text, "action": a })));
    }

    pub fn label(&self, space: &str) -> String {
        self.store.now.spaces.get(space).and_then(|s| s.title.clone()).unwrap_or_else(|| space.into())
    }

    pub fn is_local(&self, space: &str) -> bool {
        space == HERE || space.starts_with('~')
    }

    /// Its colour, how strong that is, and its icon.
    pub fn look_of(&self, space: &str) -> (f64, f64, String) {
        let s = &self.store.now;
        let look = s.spaces.get(space).cloned().unwrap_or_default();
        let names = self.server_names();
        let at = names.iter().position(|n| n == space).unwrap_or(names.len());
        let main = space == HERE;
        (look.hue.unwrap_or(if main { 240. } else { HUES[at % HUES.len()] }), look.tone.unwrap_or(if main { 0.35 } else { 1. }), look.icon.unwrap_or_default())
    }

    pub fn state(&self) -> Value {
        let s = &self.store.now;
        let spaces: Vec<Value> = s
            .order
            .iter()
            .map(|name| {
                let (main, local, (hue, tone, icon)) = (name == HERE, self.is_local(name), self.look_of(name));
                json!({
                    "name": name, "label": self.label(name), "local": local, "main": main, "status": self.status_of(name),
                    "hue": hue, "tone": tone, "icon": icon,
                })
            })
            .collect();
        let here = spaces.iter().find(|v| v["name"] == self.space.as_str()).cloned().unwrap_or_default();
        let known = self.known(&self.space);
        let local = here["local"] == true;
        json!({
            "mac": true, "full": self.full, "side": s.side, "width": s.width,
            "dock": {
                "open": self.dock_size > 0., "side": s.dock.side, "pane": s.dock.pane, "size": self.dock_size,
                "live": self.dock_live, "on": if self.subject().is_some_and(|id| self.phone_at(id).is_some()) { "phone" } else { "page" },
                "phone": self.current().map_or("", |i| self.phone_name(self.tabs[i].id)),
            },
            "notes": self.notes.waiting(), "notesRev": self.notes.rev, "pick": self.picking(), "picks": if self.picks_phone() { "phone" } else { "page" }, "space": self.space, "homeRev": self.home_rev, "spaces": spaces,
            "tabs": self.tabs.iter().map(|t| { let mut v = t.state(); (v["phone"], v["tools"]) = (json!(self.phone_name(t.id)), json!(if t.aim && self.phone_of(t.id).is_some() { "phone" } else { "page" })); v }).collect::<Vec<_>>(), "active": self.current().map(|i| self.tabs[i].id), "extra": self.extra_state(), "favs": s.favs,
            "engine": { "id": engine(&s.engine).id, "name": engine(&s.engine).name }, "tools": self.tools_here(),
            "here": {
                "name": self.space, "label": here["label"], "place": if local { HERE } else { &self.space }, "main": here["main"], "local": local, "status": here["status"],
                "error": self.servers.get(&self.space).map_or("", |s| &s.error), "apps": known.and_then(|k| k.apps.as_ref()), "appsError": known.map_or("", |k| &k.apps_error), "health": known.and_then(|k| k.health.as_ref()),
                "route": self.route(),
            },
            "exit": { "name": s.exit, "up": self.status_of(&s.exit) == "up" && !s.exit.is_empty() }, "ask": self.asks.first().map(Asked::state), "prompt": self.prompted(), "welcome": self.welcome(),
        })
    }

    pub fn keep(&mut self) {
        self.saving = false;
        for space in self.store.now.order.clone() {
            let of = |kind: &str, most: usize| {
                self.tabs.iter().filter(|t| t.space == space && t.kind == kind && !t.url.is_empty()).map(Tab::kept).take(most).collect()
            };
            let (pins, tabs) = (of("pin", usize::MAX), of("today", 60));
            let kept = self.store.now.spaces.entry(space).or_default();
            (kept.pins, kept.tabs) = (pins, tabs);
        }
        self.store.save();
    }

    // ---- what the interface can ask for ----
    pub fn act(&mut self, kind: &str, d: &Value) -> Result<Answer, String> {
        let id = d.as_u64().map(|n| n as u32);
        let text = d.as_str().unwrap_or_default();
        match kind {
            "ready" => {
                self.ready = true;
                if self.passing {
                    println!("ready at {}", history::now());
                }
                self.push();
            }
            "raise" => {
                self.raised = d.as_str().is_some_and(|s| !s.is_empty()) || *d == true;
                self.layout();
                if text == "focus" {
                    self.window.focus(&self.ui);
                } else if !self.raised {
                    self.focus();
                }
            }
            "welcome" => {
                if self.phone_in_front().is_some() {
                    self.bring(None);
                }
                self.welcoming = true;
                // A test says so when it wants the film, which would cover the screen.
                if !self.passing || text == "over" {
                    self.play();
                }
                self.push();
            }
            "welcomed" => {
                (self.welcoming, self.store.now.welcome) = (false, false);
                #[cfg(not(target_os = "macos"))]
                self.window.night(false);
                self.keep();
                self.push();
            }
            "shown" => self.film_may_go(),
            "drag" => self.window.drag(self.main),
            "zoom" => self.window.zoom(),
            "trouble" => eprintln!("The screens report: {text}"),
            "go" => {
                let typed = d["text"].as_str().unwrap_or(text);
                let error = match to_url(typed, &self.store.now.engine) {
                    Some(url) => self.open(&url, How { fresh: d["fresh"] == true, mine: true, ..How::default() }),
                    None => Some("That kind of address cannot be opened here.".into()),
                };
                return Ok(Some(json!(error)));
            }
            "openUrl" if text.starts_with("http:") || text.starts_with("https:") => {
                return Ok(Some(json!(self.open(text, How { fresh: true, mine: true, ..How::default() }))));
            }
            "openPort" => {
                let port = d.as_u64().or_else(|| text.parse().ok()).and_then(|p| u16::try_from(p).ok()).ok_or("no such port")?;
                match self.in_space(&self.space).into_iter().find(|&i| is_local(&self.tabs[i].url) && port_of(&self.tabs[i].url) == Some(port)) {
                    Some(i) => self.select(self.tabs[i].id),
                    None => return Ok(Some(json!(self.open(&format!("http://localhost:{port}/"), How { fresh: true, mine: true, ..How::default() })))),
                }
            }
            "openFav" => match self.in_space(&self.space).into_iter().find(|&i| self.tabs[i].fav.as_deref() == Some(text)) {
                Some(i) => self.select(self.tabs[i].id),
                None => {
                    let icon = self.store.now.favs.iter().find(|f| f.url == text).map(|f| f.icon.clone()).ok_or("no such favourite")?;
                    let space = self.space.clone();
                    let i = self.new_tab(&space, "fav");
                    (self.tabs[i].fav, self.tabs[i].icon) = (Some(text.into()), icon);
                    let id = self.tabs[i].id;
                    self.front.insert(space, id);
                    self.open(text, How { tab: Some(id), mine: true, ..How::default() });
                }
            },
            "selectTab" => id.into_iter().for_each(|id| self.select(id)),
            "closeTab" => id.into_iter().for_each(|id| self.close(id, false)),
            "reopen" => self.reopen(),
            "moveTab" => self.move_tab(d),
            "pin" => self.pin(id),
            "clearToday" => {
                let ids: Vec<u32> = self.in_space(&self.space).into_iter().filter(|&i| self.tabs[i].kind == "today").map(|i| self.tabs[i].id).collect();
                let group: Vec<_> =
                    self.tabs.iter().filter(|t| ids.contains(&t.id) && !t.url.is_empty()).map(|t| (t.space.clone(), "today", t.kept())).collect();
                if ids.is_empty() {
                    return Ok(None);
                }
                self.closed.push(group);
                for &id in &ids {
                    self.close(id, true);
                }
                let words = if ids.len() == 1 { "1 tab closed".into() } else { format!("{} tabs closed", ids.len()) };
                self.toast(&words, Some(json!({ "label": "Undo", "act": "reopen" })));
            }
            "pane" => {
                let name = d["name"].as_str().unwrap_or(text);
                if !["dev", "term", "net", "notes"].contains(&name) {
                    return Err("no such pane".into());
                }
                let dock = &mut self.store.now.dock;
                if dock.open && dock.pane == name && d["stay"] != true {
                    return self.act("dockShut", &Value::Null);
                }
                (dock.open, dock.pane) = (true, name.into());
                self.keep();
                if name == "term" {
                    self.show_terminal(false, d["fresh"] == true);
                }
                self.push();
            }
            "newShell" => return self.act("pane", &json!({ "name": "term", "stay": true, "fresh": true })),
            "aim" => {
                if let Some(tab) = self.current().map(|i| self.tabs[i].id) {
                    self.aim(self.phone_of(tab).filter(|_| text == "phone").map_or(tab, |i| self.phones[i].id));
                }
            }
            "dock" => {
                let dock = &self.store.now.dock;
                return if dock.open { self.act("dockShut", &Value::Null) } else { self.act("pane", &json!({ "name": dock.pane })) };
            }
            "dockShut" => {
                self.store.now.dock.open = false;
                self.tabs.iter_mut().for_each(Tab::shut_tools);
                self.phones.iter_mut().for_each(crate::phone::Phone::shut_tools);
                self.order = None;
                self.keep();
                self.push();
                self.focus();
            }
            "dockSide" => {
                let dock = &mut self.store.now.dock;
                dock.side = if dock.side == "bottom" { "right" } else { "bottom" }.into();
                self.keep();
                self.push();
            }
            "dockSize" => {
                if let Some(n) = d.as_f64() {
                    let (n, dock) = (n.clamp(140., 4000.).round(), &mut self.store.now.dock);
                    if dock.side == "bottom" {
                        dock.tall = n
                    } else {
                        dock.wide = n
                    }
                    self.push();
                }
            }
            "home" => {
                self.front.remove(&self.space);
                self.home_rev += 1;
                self.push();
                self.refresh(&self.space.clone());
            }
            "space" => self.enter(text),
            "back" | "forward" | "stop" | "reload" => {
                let Some(i) = self.current() else {
                    if kind == "reload" {
                        self.refresh(&self.space.clone());
                    }
                    return Ok(None);
                };
                if let Some((url, _)) = self.tabs[i].error.clone().filter(|_| kind == "reload") {
                    self.open(&url, How { tab: Some(self.tabs[i].id), ..How::default() });
                } else if let Some(view) = &self.tabs[i].view {
                    match kind {
                        "back" => view.back(),
                        "forward" => view.forward(),
                        "stop" => view.stop(),
                        _ => view.reload(false),
                    }
                }
                self.tabs[i].error = None;
                self.push();
            }
            "copyLink" => {
                if let Some(url) = self.current().map(|i| self.tabs[i].url.clone()).filter(|u| !u.is_empty()) {
                    engine::copy(self.main, &url);
                    self.toast("Link copied", None);
                }
            }
            "side" => {
                self.store.now.side = !self.store.now.side;
                self.raised = false;
                self.keep();
                self.push();
            }
            "width" => {
                self.store.now.width = d.as_f64().filter(|n| *n != 0.).unwrap_or(248.).round().clamp(210., 420.);
                self.layout();
                self.push();
            }
            "look" => return Ok(Some(self.look(text))),
            "guess" => return Ok(self.guess(text)),
            "startPage" => {
                let recent: Vec<Value> = self
                    .history
                    .recent(&self.space, 6)
                    .into_iter()
                    .map(|p| json!({ "shown": pretty(&p.url), "icon": self.history.icon(&p.url), "url": p.url, "title": p.title, "at": p.at, "n": p.n }))
                    .collect();
                return Ok(Some(
                    json!({ "recent": recent, "servers": if self.is_local(&self.space) { self.server_list() } else { Vec::new() }, "mine": if self.is_local(&self.space) { None } else { self.server_list().into_iter().find(|v| v["name"] == self.space.as_str()) }, "machine": self.known(&self.space).map_or_else(|| json!({ "beats": [], "now": null }), |k| json!(k.beats)) }),
                ));
            }
            _ => {
                return self
                    .act_on_phone(kind, d)
                    .or_else(|| self.act_on_extra(kind, d))
                    .or_else(|| self.act_on_page(kind, d))
                    .or_else(|| self.act_on_space(kind, d))
                    .or_else(|| self.act_on_tools(kind, d))
                    .or_else(|| self.act_on_notes(kind, d))
                    .or_else(|| self.act_on_request(kind, d))
                    .unwrap_or_else(|| Err(format!("not here yet: {kind}")));
            }
        }
        Ok(None)
    }

    /// What the command bar offers for the words typed so far.
    pub fn look(&self, typed: &str) -> Value {
        let (text, engine) = (typed.trim(), engine(&self.store.now.engine));
        let words: Vec<String> = text.to_lowercase().split_whitespace().map(Into::into).collect();
        let first = to_url(text, engine.id);
        let current = self.current();
        let tabs: Vec<Value> = (0..self.tabs.len())
            .filter(|&i| Some(i) != current && !self.tabs[i].url.is_empty())
            .filter(|&i| {
                let t = &self.tabs[i];
                let all = format!("{} {}", t.title, t.url).to_lowercase();
                if words.is_empty() { t.space == self.space } else { words.iter().all(|w| all.contains(w.as_str())) }
            })
            .take(4)
            .map(|i| {
                let t = &self.tabs[i];
                let space = (t.space != self.space).then(|| self.label(&t.space));
                json!({ "id": t.id, "title": t.state()["title"], "site": pages::shown(&t.url), "icon": t.icon, "space": space })
            })
            .collect();
        let open: Vec<&str> = tabs.iter().filter_map(|t| t["id"].as_u64()).filter_map(|id| self.at(id as u32)).map(|i| self.tabs[i].url.as_str()).collect();
        let mine = |t: &&Value| t["space"].is_null();
        let ports: Vec<u16> = tabs
            .iter()
            .filter(mine)
            .filter_map(|t| t["id"].as_u64())
            .filter_map(|id| self.at(id as u32))
            .map(|i| &self.tabs[i].url)
            .filter(|u| is_local(u))
            .filter_map(|u| port_of(u))
            .collect();
        let been = if words.is_empty() { self.history.recent(&self.space, 5) } else { self.history.find(&self.space, text, 5, history::now()) };
        let pages: Vec<Value> = been
            .iter()
            .filter(|p| !open.contains(&p.url.as_str()) && first.as_ref() != Some(&p.url))
            .take(4)
            .map(|p| json!({ "url": p.url, "title": if p.title.is_empty() { pretty(&p.url) } else { p.title.clone() }, "site": pages::shown(&p.url), "icon": self.history.icon(&p.url) }))
            .collect();
        let shown = first.as_ref().map(|u| if is_search(text) { pretty(&format!("{}{}", engine.url, encode(text))) } else { pretty(u) });
        json!({ "first": shown.map(|url| json!({ "search": is_search(text), "text": text, "url": url })), "engine": engine.name, "tabs": tabs, "apps": self.running(&words, &ports), "pages": pages })
    }

    /// Keeps the way back to the screens while something is done on another thread.
    pub fn hold(&mut self, reply: Reply) -> u32 {
        self.next += 1;
        self.waiting.insert(self.next, reply);
        self.next
    }

    pub fn give(&mut self, id: u32, answer: &Value) {
        if let Some(reply) = self.waiting.remove(&id) {
            reply.send(&answer.to_string());
        }
    }

    /// What the search engine makes of the first letters. It goes out the same way as the search itself would, without cookies.
    fn guess(&mut self, typed: &str) -> Answer {
        let text = typed.trim();
        let good = self.store.now.suggest && self.status_of(&self.space) == "up" && text.chars().count() > 1 && may_suggest(text);
        let Some(reply) = self.reply.take_if(|_| good) else { return Some(json!([])) };
        let id = self.hold(reply);
        let through = self.servers.get(&self.space).and_then(|s| s.port("web"));
        engine::fetch(&suggest_url(&self.store.now.engine, text), through, PATIENCE, move |answer| {
            let all = answer.map(|f| suggestions(f.status, &f.kind, &f.body)).unwrap_or_default();
            on_main(move |_| on_app(|a| a.give(id, &json!(all))));
        });
        None
    }

    /// Everything that runs for this app, for measuring.
    pub fn processes(&self) -> std::collections::BTreeSet<i32> {
        let pages = self.tabs.iter().filter_map(|t| t.view.as_ref());
        pages.chain([&self.ui]).chain(&self.shells.view).flat_map(View::processes).filter(|p| *p > 0).collect()
    }

    /// Asks the interface something, for tests.
    pub fn ask(&self, script: &str) {
        let what = script.to_string();
        self.ui.ask(script, move |r| println!("{what} -> {r:?}"));
    }

    /// The page in front, the one on the phone, or our own screens, for tests.
    #[cfg(debug_assertions)]
    pub fn view_for_test(&self, which: &str) -> Option<&View> {
        match which {
            "page" => self.tabs[self.current()?].view.as_ref(),
            "phone" => self.phone_page(),
            "film" => self.film.as_ref().map(|f| &f.view),
            _ => Some(&self.ui),
        }
    }

    /// Asks the page in front something, for tests.
    pub fn ask_page(&self, script: &str) {
        let what: String = script.chars().take(60).collect();
        if let Some(view) = self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            view.ask(script, move |r| println!("page: {what} -> {r:?}"));
        }
    }

    fn seen_tools(&self) -> Option<&Tools> {
        self.open_tools_of(self.subject()?)
    }

    fn open_tools_of(&self, id: u32) -> Option<&Tools> {
        self.at(id).map_or_else(|| self.phones[self.phone_at(id)?].dev.as_ref(), |i| self.tabs[i].dev.as_ref())
    }

    /// Asks the developer tools something, for tests.
    pub fn ask_tools(&self, script: &str) {
        let what = script.to_string();
        if let Some(tools) = self.seen_tools() {
            tools.ask(script, move |r| println!("tools: {what} -> {r:?}"));
        }
    }

    /// Asks the terminal's page something, for tests.
    pub fn ask_terminal(&self, script: &str) {
        let what = script.to_string();
        if let Some(view) = &self.shells.view {
            view.ask(script, move |r| println!("terminal: {what} -> {r:?}"));
        }
    }

    /// Pictures of the interface and of the page in front, for tests. They come later, one call each.
    pub fn pictures(&self, done: impl Fn(&'static str, Option<Vec<u8>>) + Clone + 'static) {
        let mine = done.clone();
        // Out of sight, WebKit holds animations at their start, so they are brought to their end first.
        let end = "document.getAnimations().map(a => { try { a.finish(); } catch { a.cancel(); } }).length";
        self.ui.ask(end, move |_| {
            let mine = mine.clone();
            with(|a| a.ui.picture(move |p| mine("ui", p)));
        });
        match self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            Some(view) => view.picture({
                let done = done.clone();
                move |p| done("page", p)
            }),
            None => done("page", None),
        }
        match self.extra_view() {
            Some(view) => view.picture({
                let done = done.clone();
                move |p| done("extra", p)
            }),
            None => done("extra", None),
        }
        match &self.shells.view {
            Some(view) => view.picture({
                let done = done.clone();
                move |p| done("terminal", p)
            }),
            None => done("terminal", None),
        }
        match self.seen_tools() {
            Some(tools) => tools.picture(move |p| done("dev", p)),
            None => done("dev", None),
        }
    }
}

/// Waits until the system, or a person in a terminal, asks the app to stop.
#[cfg(windows)]
async fn stopped() {
    let Ok(mut int) = tokio::signal::windows::ctrl_c() else { return };
    int.recv().await;
    on_main(engine::quit);
}

/// Waits until the system, or a person in a terminal, asks the app to stop.
#[cfg(unix)]
async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int), Ok(mut hang)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt()), signal(SignalKind::hangup())) else {
        return;
    };
    tokio::select! { _ = term.recv() => {}, _ = int.recv() => {}, _ = hang.recv() => {} }
    on_main(engine::quit);
}

/// The next place in a list that goes round.
fn around(len: usize, at: Option<usize>, by: isize) -> Option<usize> {
    let from = at.map_or(if by > 0 { -1 } else { 0 }, |i| i as isize);
    (len > 0).then(|| (from + by).rem_euclid(len as isize) as usize)
}

/// A request from the interface: ["what", data].
fn heard(text: String, reply: Reply) {
    let Ok(Value::Array(parts)) = serde_json::from_str(&text) else { return reply.refuse("not understood") };
    let kind = parts.first().and_then(Value::as_str).unwrap_or_default();
    let mut reply = Some(reply);
    let done = with(|a| {
        a.reply = reply.take();
        (a.act(kind, parts.get(1).unwrap_or(&Value::Null)), a.reply.take())
    });
    match (done, reply) {
        (Some((Ok(Some(answer)), Some(reply))), _) => reply.send(&answer.to_string()),
        (Some((Ok(None), Some(reply))), _) => reply.send(""),
        (Some((Err(why), Some(reply))), _) => {
            eprintln!("{kind}: {why}");
            reply.refuse(&why);
        }
        // Whoever took the way back answers later.
        (Some((_, None)), _) | (None, None) => {}
        (None, Some(reply)) => reply.refuse("not ready"),
    }
}
