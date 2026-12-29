//! What pages tell and ask, and what a person can do on a page: menus, finding text, files, questions.
use crate::{
    app::{Answer, App, How, Tab, on_app},
    history,
};
use engine::{Item, Layer, Main, No, Question, Role, Said, Saving, Touched, Trip, View, ask, copy, later, save_as, soon};
use gate::Grants;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use tools::{
    address::{is_local, port_of, pretty},
    search::{encode, engine},
    tell::{short, visible},
};
use url::{Host, Url};

/// Text being looked for in a page.
#[derive(Default)]
pub struct Find {
    text: String,
    at: Option<(usize, usize)>,
}

impl Find {
    pub fn state(&self) -> Value {
        match self.at {
            Some((at, of)) => json!({ "text": self.text, "at": at, "of": of }),
            None => json!({ "text": self.text }),
        }
    }
}

/// A question about a page, in the bar above it.
pub struct Notice {
    pub id: u32,
    pub text: String,
    pub yes: String,
    pub ask: Ask,
}

pub enum Ask {
    Local { url: String, fresh: bool },
    Window { url: String },
    Files { urls: Vec<String> },
    Port { port: u16 },
}

impl Notice {
    pub fn state(&self) -> Value {
        let kind = match self.ask {
            Ask::Local { .. } => "local",
            Ask::Window { .. } => "window",
            Ask::Files { .. } => "files",
            Ask::Port { .. } => "port",
        };
        json!({ "id": self.id, "kind": kind, "text": self.text, "yes": self.yes })
    }
}

/// How close an address is by the look of it: 0 the internet, 1 the network around this computer, 2 this computer.
pub fn near(url: &str) -> u8 {
    let Ok(u) = Url::parse(url) else { return 0 };
    if !matches!(u.scheme(), "http" | "https" | "ws" | "wss") {
        return 0;
    }
    u.host().map_or(0, |h| {
        near_host(&match h {
            Host::Domain(d) => d.to_string(),
            Host::Ipv4(a) => a.to_string(),
            Host::Ipv6(a) => a.to_string(),
        })
    })
}

fn near_host(host: &str) -> u8 {
    if gate::address::is_local_name(host) { 2 } else { gate::address::closeness(host).unwrap_or(0) }
}

/// Where a page may go by itself. Not closer to home than it is, and not behind your other logins, unless you allowed that port: that is how a sign-in page brings you back.
///
/// On a server the proxy judges everything but localhost, because only it knows what a name leads to there.
pub fn may(profile: &'static str, grants: Arc<Grants>, server: bool) -> engine::May {
    Rc::new(move |t: &Trip| {
        let blank = t.address.is_empty() || t.address == "about:blank";
        let web = t.address.starts_with("http:") || t.address.starts_with("https:");
        // On a server the proxy sees who a frame belongs to, and what a frame makes up itself comes from nowhere.
        if t.sent || t.again || (t.frame && (server || !web)) {
            return Ok(());
        }
        if !blank && !web {
            return Err(No::Never);
        }
        let (to, local) = (near(t.address), is_local(t.address));
        let granted = local && port_of(t.address).is_some_and(|p| grants.has(p));
        if to > 0 && (local || !server) && ((local && profile == "web" && !t.frame) || (near_host(t.by) < to && (!granted || t.frame))) {
            return Err(No::Closer);
        }
        if t.window && !t.clicked { Err(No::Unasked) } else { Ok(()) }
    })
}

/// Where a page is, in few words.
pub fn shown(url: &str) -> String {
    let p = pretty(url);
    let host = Url::parse(url).ok().and_then(|u| u.host_str().map(|h| u.port().map_or_else(|| h.to_string(), |p| format!("{h}:{p}"))));
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    match host.filter(|h| !h.is_empty()) {
        None => visible(&cut(&p, 60)),
        Some(h) => {
            let rest = p.split_once(&h).map_or("", |(_, r)| r);
            visible(&format!("{}{}", short(&h, 60), cut(rest, 60usize.saturating_sub(h.len()))))
        }
    }
}

/// How the proxy names an address: host and port.
pub fn target(url: &str) -> String {
    let Ok(u) = Url::parse(url) else { return String::new() };
    format!("{}:{}", host_of(url), u.port_or_known_default().unwrap_or(80))
}

pub fn capital(text: String) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |c| c.to_uppercase().chain(all).collect())
}

fn host_of(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.trim_matches(['[', ']']).to_string())).unwrap_or_default()
}

/// The kind of a picture, by how it starts. WebKit only knows what the page wrote in its link, and that is often nothing.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    const STARTS: [(&[u8], &str); 6] = [
        (b"\x89PNG", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF8", "image/gif"),
        (b"\0\0\x01\0", "image/x-icon"),
        (b"RIFF", "image/webp"),
        (b"\0\0\x02\0", "image/x-icon"),
    ];
    let text = || String::from_utf8_lossy(&bytes[..bytes.len().min(2000)]).trim_start_matches('\u{feff}').trim_start().to_ascii_lowercase();
    STARTS.iter().find(|s| bytes.starts_with(s.0)).map(|s| s.1).or_else(|| (text().starts_with('<') && text().contains("<svg")).then_some("image/svg+xml"))
}

/// What a page hands over is checked like anything else it says.
fn is_icon(png: &str) -> bool {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let Some(b) = (png.len() < 9000).then(|| STANDARD.decode(png).ok()).flatten().filter(|b| b.len() > 24) else { return false };
    b.starts_with(&[0x89, b'P', b'N', b'G']) && b[16..24] == [0, 0, 0, 32, 0, 0, 0, 32]
}

impl Tab {
    /// Takes over what the view knows better.
    fn refresh(&mut self) {
        let Some(view) = self.view.as_ref().filter(|_| self.here) else { return };
        let (url, title) = (view.address(), view.title());
        if url.starts_with("http:") || url.starts_with("https:") {
            self.url = url;
        }
        if !title.is_empty() {
            self.title = title;
        }
    }

    /// The host of the page, for a question about it.
    fn name(&self) -> String {
        let host = host_of(&self.url);
        short(&visible(if self.here && !host.is_empty() { &host } else { "This page" }), 24)
    }
}

impl App {
    /// Something a page told about itself.
    pub fn said(&mut self, id: u32, what: Said) {
        // A download goes on when its page is closed.
        if let Said::File(Saving::Done { path, why }) = what {
            return self.saved(&path, &why);
        }
        let Some(i) = self.at(id) else { return };
        let t = &mut self.tabs[i];
        match what {
            Said::Changed => {
                let before = t.url.clone();
                t.refresh();
                let (space, url, title, moved) = (t.space.clone(), t.url.clone(), t.title.clone(), t.here && t.url != before);
                if moved {
                    self.visited(&space, &url);
                    self.went(id, false);
                } else {
                    self.history.name(&space, &url, &title);
                }
            }
            Said::Finished => {
                t.going.clear();
                t.refresh();
            }
            Said::Going { address } => {
                (t.error, t.notice, t.find) = (None, None, None);
                if t.here && address != t.url {
                    t.going = address;
                }
            }
            Said::Came => {
                t.here = true;
                t.going.clear();
                (t.error, t.saves, t.many, t.icon_nth) = (None, 0, false, usize::MAX);
                t.ai.new_page();
                t.title.clear();
                t.refresh();
                let (space, url) = (t.space.clone(), t.url.clone());
                t.icon = self.history.icon(&url);
                self.visited(&space, &url);
                self.went(id, false);
            }
            Said::Failed { address, words, code } => {
                // A proxy that says no is an error without an address.
                let address = if address.is_empty() { t.going.clone() } else { address };
                // The proxy stopped it and you are being asked: the page that wanted it stays.
                if t.here && matches!(&t.notice, Some(Notice { ask: Ask::Local { url, .. }, .. }) if target(url) == target(&address)) {
                    t.going.clear();
                    return self.push();
                }
                let why =
                    self.servers.get(&t.space).map_or_else(|| self.own_reason(&target(&address)), |s| s.reasons.lock().ok()?.get(&target(&address)).cloned());
                let t = &mut self.tabs[i];
                t.going.clear();
                if !address.is_empty() {
                    t.url.clone_from(&address);
                    t.title = host_of(&address);
                }
                t.error = Some((t.url.clone(), capital(why.unwrap_or_else(|| failure(code, &words)))));
            }
            Said::Crashed => t.error = Some((t.url.clone(), "This page stopped working. Reload to open it again.".into())),
            Said::Closed => return self.close(id, false),
            Said::Window(view) => return self.opened(i, view),
            Said::Wants { address, by, fresh, why } => {
                let host = |url: &str| {
                    Url::parse(url).ok().and_then(|u| u.host_str().map(|h| u.port().map_or_else(|| h.to_string(), |p| format!("{h}:{p}")))).unwrap_or_default()
                };
                let (who, to) = (if by.is_empty() { t.name() } else { short(&visible(&by), 24) }, short(&visible(&host(&address)), 40));
                match why {
                    No::Closer => {
                        let place = if self.is_local(&self.tabs[i].space) { crate::saved::HERE.into() } else { self.tabs[i].space.clone() };
                        let on = if near(&address) == 1 { "your own network" } else { &place };
                        self.wonder(i, format!("{who} wants to open {to} on {on}."), "Open it", Ask::Local { url: address, fresh });
                    }
                    No::Unasked if address.starts_with("http") => {
                        self.wonder(i, format!("{who} wants to open {to} in a new tab."), "Open it", Ask::Window { url: address })
                    }
                    _ => {}
                }
            }
            Said::Menu(at) => return self.page_menu(i, at),
            Said::Found { at, of } => {
                if let Some(find) = t.find.as_mut().filter(|f| !f.text.is_empty()) {
                    find.at = Some((at, of));
                }
            }
            Said::Icon { nth, bytes } => {
                if let Some((view, kind)) = t.view.as_ref().filter(|_| nth < t.icon_nth).zip(kind_of(&bytes)) {
                    let url = t.url.clone();
                    view.draw_small(kind, &bytes, move |png| {
                        if let Some(png) = png.filter(|p| is_icon(p)) {
                            on_app(|a| a.icon(id, &url, nth, &format!("data:image/png;base64,{png}")));
                        }
                    });
                }
                return;
            }
            Said::File(Saving::Wish(wish)) => {
                t.going.clear(); // the page stays where it is
                // The first file a page wants to save is its own business: you are asked where to put it. After that it needs your word.
                if !t.many && t.saves > 0 {
                    let (who, url) = (t.name(), wish.address.clone());
                    match &mut t.notice {
                        Some(Notice { ask: Ask::Files { urls }, .. }) if urls.len() < 20 => urls.push(url),
                        _ => self.wonder(i, format!("{who} wants to save more files."), "Save them", Ask::Files { urls: vec![url] }),
                    }
                    return self.push();
                }
                t.saves += 1;
                let folder = std::env::home_dir().map(|h| h.join("Downloads"));
                // A test is not asked where to.
                if self.passing {
                    let to = self.folder.join(Path::new(&wish.name).file_name().unwrap_or_default());
                    return wish.save(&to);
                }
                let (name, wish) = (wish.name.clone(), std::cell::Cell::new(Some(wish)));
                return save_as(self.main, None, &name, folder.as_deref(), move |to| {
                    if let (Some(to), Some(wish)) = (to, wish.take()) {
                        wish.save(&to);
                    }
                });
            }
            Said::File(Saving::Done { .. }) => {}
            Said::Log { bad, text } => return t.ai.note(if bad { "error" } else { "warning" }, &text),
            Said::Told { text, reply } => return self.told(id, &text, reply),
        }
        self.push();
    }

    fn icon(&mut self, id: u32, url: &str, nth: usize, data: &str) {
        let Some(t) = self.at(id).map(|i| &mut self.tabs[i]).filter(|t| t.url == url && nth < t.icon_nth) else { return };
        t.icon_nth = nth;
        if t.icon != data {
            data.clone_into(&mut t.icon);
            self.history.set_icon(url, data);
            self.flush_later();
            self.push();
        }
    }

    fn visited(&mut self, space: &str, url: &str) {
        self.history.visit(space, url, "", history::now());
        self.home_rev += 1;
        self.flush_later();
    }

    fn flush_later(&mut self) {
        if !std::mem::replace(&mut self.flushing, true) {
            later(Duration::from_secs(5), |_| {
                on_app(|a| {
                    a.flushing = false;
                    a.history.flush();
                });
            });
        }
    }

    /// Asks one thing at a time: a page cannot swap the question you are reading for another.
    fn wonder(&mut self, i: usize, text: String, yes: &str, ask: Ask) {
        if self.tabs[i].notice.is_none() {
            let id = self.next;
            self.next += 1;
            self.tabs[i].notice = Some(Notice { id, text, yes: yes.into(), ask });
            self.push();
        }
    }

    pub fn ask_for_port(&mut self, i: usize, port: u16, server: &str) {
        let t = &self.tabs[i];
        let itself = is_local(&t.url) && port_of(&t.url) == Some(port);
        let who = if itself { "This page".into() } else { t.name() };
        self.wonder(i, format!("{who} wants to use port {port} on {server}."), &format!("Allow port {port}"), Ask::Port { port });
    }

    /// The ports of localhost that pages of this space may use.
    pub fn grants_of(&self, space: &str) -> Arc<Grants> {
        self.servers.get(space).map_or_else(|| self.grants.clone(), |s| s.grants.clone())
    }

    /// A page opened a window: it becomes the tab after it.
    fn opened(&mut self, from: usize, view: View) {
        let (space, profile, id) = (self.tabs[from].space.clone(), self.tabs[from].profile, self.next);
        let (peer, ahead) = (self.tabs[from].id, self.front.get(&space) == Some(&self.tabs[from].id));
        self.new_tab(&space, "today");
        if let Some(i) = self.at(peer).filter(|&i| self.tabs[i].kind == "today") {
            let t = self.tabs.remove(0);
            self.tabs.insert(i, t);
        }
        view.hear(Rc::new(move |s| on_app(|a| a.said(id, s))));
        view.round(10.);
        view.awake(self.passing);
        self.window.add(&view);
        self.order = None;
        if let Some(t) = self.at(id).map(|i| &mut self.tabs[i]) {
            (t.view, t.profile) = (Some(view), profile);
        }
        // Only the page in front can put another one there.
        if ahead {
            self.front.insert(space, id);
        }
        self.push();
    }

    fn page_menu(&mut self, i: usize, at: Touched) {
        let (id, space, line) = (self.tabs[i].id, self.tabs[i].space.clone(), Item::line);
        let mut items = Vec::new();
        if at.link.starts_with("http:") || at.link.starts_with("https:") {
            let (open, link) = (at.link.clone(), at.link.clone());
            items.extend([
                Item::call("Open link in new tab", "", move || on_app(|a| a.follow(id, &open))),
                Item::call("Copy link", "", move || on_app(|a| a.copied(&link))),
                line(),
            ]);
        }
        let text = at.text.trim().to_string();
        if at.field {
            items.extend([Item::role("Cut", Role::Cut), Item::role("Copy", Role::Copy), Item::role("Paste", Role::Paste), line()]);
        } else if !text.is_empty() {
            let engine = engine(&self.store.now.engine);
            let label = format!("Search {} for “{}”", engine.name, text.chars().take(30).collect::<String>());
            let url = format!("{}{}", engine.url, encode(&text));
            items.extend([
                Item::role("Copy", Role::Copy),
                Item::call(&label, "", move || {
                    on_app(|a| {
                        a.open(&url, How { fresh: true, space: Some(space.clone()), ..How::default() });
                    });
                }),
                line(),
            ]);
        }
        let back = self.tabs[i].view.as_ref().is_some_and(View::can_back);
        items.extend([
            Item::call("Back", "", move || on_app(|a| a.chosen("back", &Value::Null))).on(back),
            Item::call("Reload", "", move || on_app(|a| a.chosen("reload", &Value::Null))),
            line(),
            inspect(self.tabs[i].id, &at),
        ]);
        // Whoever shows the menu waits until it closes, so nothing may be held while it does.
        let at = std::cell::Cell::new(Some((at, items)));
        soon(self.main, move |main| {
            if let Some((at, items)) = at.take() {
                at.show(main, items);
            }
        });
    }

    pub fn copied(&self, url: &str) {
        copy(self.main, url);
        self.toast("Link copied", None);
    }

    /// Something in a page says where to go, so it may go only where the page could go itself. Anything closer to home is asked about first.
    pub fn follow(&mut self, id: u32, url: &str) {
        let Some(i) = self.at(id) else { return };
        let t = &self.tabs[i];
        let by = if t.here { host_of(&t.url) } else { String::new() };
        let trip = Trip { address: url, by: &by, window: true, clicked: true, get: true, ..Trip::default() };
        match may(t.profile, self.grants_of(&t.space), !self.is_local(&t.space))(&trip) {
            Ok(()) => {
                self.open(url, How { fresh: true, space: Some(t.space.clone()), by: Some(by), ..How::default() });
            }
            Err(why) => self.said(id, Said::Wants { address: url.into(), by, fresh: true, why }),
        }
    }

    fn saved(&mut self, path: &Path, why: &str) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if why.is_empty() {
            from_away(path.into());
            self.toast(&format!("Downloaded {name}"), Some(json!({ "label": "Show", "act": "reveal", "data": path.to_string_lossy() })));
        } else {
            self.toast(&format!("{name} did not download"), None);
        }
    }

    pub fn act_on_page(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        let current = self.current().filter(|&i| self.tabs[i].view.is_some());
        match kind {
            "find" => {
                let t = &mut self.tabs[current?];
                let text = d["text"].as_str().unwrap_or_default();
                let find = t.find.get_or_insert_default();
                text.clone_into(&mut find.text);
                if let Some(view) = &t.view {
                    if text.is_empty() {
                        find.at = None;
                        view.find_done();
                    } else {
                        view.find(text, d["back"] == true);
                    }
                }
            }
            "findOpen" => {
                self.tabs[current?].find.get_or_insert_default();
                self.push();
                self.window.focus(&self.ui);
                self.tell("focusFind", &Value::Null);
                return Some(Ok(None));
            }
            "findDone" => {
                let t = &mut self.tabs[current?];
                if t.find.take().is_some() {
                    if let Some(view) = &t.view {
                        view.find_done();
                    }
                    self.focus();
                }
            }
            "notice" => {
                let i = current?;
                let n = self.tabs[i].notice.take_if(|n| d["id"].as_u64() == Some(n.id.into()))?;
                let (id, space) = (self.tabs[i].id, self.tabs[i].space.clone());
                if d["yes"] == true {
                    match n.ask {
                        Ask::Local { url, fresh } => {
                            return Some(Ok(Some(json!(self.open(&url, How { tab: Some(id), fresh, space: Some(space), mine: true, ..How::default() })))));
                        }
                        Ask::Window { url } => {
                            return Some(Ok(Some(json!(self.open(&url, How { fresh: true, space: Some(space), mine: true, ..How::default() })))));
                        }
                        Ask::Port { port } => {
                            self.allow(&space, port);
                            return Some(self.act("reload", &Value::Null));
                        }
                        Ask::Files { urls } => {
                            self.tabs[i].many = true;
                            for url in urls {
                                self.own_saves(i, &url);
                                self.tabs[i].view.iter().for_each(|v| v.save(&url));
                            }
                        }
                    }
                }
            }
            "reveal" => {
                if let Some(path) = d.as_str().map(PathBuf::from).filter(|p| p.exists()) {
                    engine::reveal(&path);
                }
                return Some(Ok(None));
            }
            "tabMenu" => {
                let i = d.as_u64().and_then(|id| self.at(id as u32))?;
                let t = &self.tabs[i];
                let (id, url, space, pin) = (t.id, t.url.clone(), t.space.clone(), t.kind == "pin");
                let mut items = vec![Item::call(if pin { "Unpin tab" } else { "Pin tab" }, "", move || on_app(|a| a.pin(Some(id))))];
                if t.kind != "fav" {
                    items.push(Item::call("Add to favourites", "", move || on_app(|a| a.move_tab(&json!({ "id": id, "kind": "fav" })))));
                }
                let link = url.clone();
                items.extend([
                    Item::line(),
                    Item::call("Copy link", "", move || on_app(|a| a.copied(&link))),
                    Item::call("Duplicate", "", move || {
                        on_app(|a| {
                            a.open(&url, How { fresh: true, space: Some(space.clone()), ..How::default() });
                        });
                    }),
                    Item::line(),
                    Item::call(if pin && t.view.is_none() { "Remove" } else { "Close tab" }, "", move || on_app(|a| a.close(id, false))),
                ]);
                self.pop(items);
                return Some(Ok(None));
            }
            "favMenu" => {
                let (link, url) = (d.as_str()?.to_string(), d.as_str()?.to_string());
                self.pop(vec![
                    Item::call("Copy link", "", move || on_app(|a| a.copied(&link))),
                    Item::call("Remove from favourites", "", move || {
                        on_app(|a| {
                            a.store.now.favs.retain(|f| f.url != url);
                            for t in a.tabs.iter_mut().filter(|t| t.fav.as_deref() == Some(&url)) {
                                (t.fav, t.kind) = (None, "today");
                            }
                            a.push();
                        });
                    }),
                ]);
                return Some(Ok(None));
            }
            _ => return None,
        }
        self.push();
        Some(Ok(None))
    }

    /// Opens a menu under the mouse. A test only writes down what is in it.
    pub fn pop(&self, items: Vec<Item>) {
        if self.passing {
            println!("menu: {}", names(&items));
        } else {
            engine::pop(self.main, items);
        }
    }

    pub fn question(&self, q: &Question, done: impl Fn(usize) + 'static) {
        // A test shows nothing. It takes the button that the test wants, the first one otherwise.
        if self.passing {
            println!("question: {} {} {:?}", q.text, q.detail, q.buttons);
            let n = self.choice;
            return soon(self.main, move |_| done(n));
        }
        ask(self.main, None, q, done);
    }
}

fn names(items: &[Item]) -> String {
    let name = |i: &Item| match &i.does {
        engine::Does::Line => "—".into(),
        engine::Does::Open(more) => format!("{} [{}]", i.label, names(more)),
        _ => format!("{}{}", if i.ticked { "✓" } else { "" }, i.label),
    };
    items.iter().map(name).collect::<Vec<String>>().join(" | ")
}

/// Shows an element in the developer tools of its page, which is in a tab or on a phone.
pub fn inspect(id: u32, at: &engine::Touched) -> Item {
    let inspect = at.inspect().map(|f| Rc::new(f) as Rc<dyn Fn(Main)>);
    Item::call("Inspect", "", move || {
        let inspect = inspect.clone();
        on_app(|a| {
            a.aim(id);
            a.chosen("pane", &json!({ "name": "dev", "stay": true }));
            a.inspect = inspect;
        });
        // Once the tools have been opened, which happens with the next drawing.
        later(Duration::from_millis(400), |main| {
            let mut show = None;
            on_app(|a| show = a.inspect.take());
            if let Some(show) = show {
                show(main);
            }
        });
    })
}

/// Why a page did not load, in the original's words. WebKit's own words say what happened, where Chromium has only a name.
pub fn failure(code: isize, words: &str) -> String {
    // From -1200 to -1206: something is wrong with the certificate or with how the connection is protected.
    if (-1206..=-1200).contains(&code) {
        return "The site’s security certificate is not valid, so the page was not opened.".into();
    }
    if code == 0 { words.into() } else { format!("The page did not load ({}).", words.trim_end_matches('.')) }
}

/// macOS warns before it opens a program that came from the internet, if the file says so.
#[cfg(target_os = "macos")]
pub fn from_away(path: PathBuf) {
    std::thread::spawn(move || {
        let b = crate::private::random::<16>();
        let hex = |r: std::ops::Range<usize>| b[r].iter().map(|n| format!("{n:02X}")).collect::<String>();
        let id = format!("{}-{}-4{}-A{}-{}", hex(0..4), hex(4..6), &hex(6..8)[1..], &hex(8..10)[1..], hex(10..16));
        let value = format!("0081;{:x};{};{id}", (history::now() / 1000.) as u64, crate::screens::NAME);
        let _ = std::process::Command::new("/usr/bin/xattr").args(["-w", "com.apple.quarantine", &value]).arg(path).status();
    });
}

/// On Linux a file that was saved cannot be started before you allow it.
#[cfg(target_os = "linux")]
pub fn from_away(_: PathBuf) {}

/// Windows warns before it opens such a program, if this note is attached to the file.
#[cfg(windows)]
pub fn from_away(path: PathBuf) {
    let mut at = path.into_os_string();
    at.push(":Zone.Identifier");
    let _ = std::fs::write(at, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_go_no_closer_to_home_than_they_are() {
        let grants = Arc::new(Grants::new([3000]));
        let (web, dev) = (may("web", grants.clone(), false), may("dev", grants, false));
        let go = |m: &engine::May, address: &str, by: &str| m(&Trip { address, by, ..Trip::default() }).err();
        assert_eq!(go(&web, "https://b.example/", "a.example"), None);
        assert_eq!(go(&web, "http://localhost:3000/", "a.example"), Some(No::Closer), "never behind the other logins, not even to an allowed port");
        assert_eq!(go(&web, "http://192.168.1.1/", "a.example"), Some(No::Closer));
        assert_eq!(go(&web, "http://192.168.1.1/", "192.168.1.7"), None);
        assert_eq!(go(&dev, "http://localhost:4000/", "localhost"), None);
        assert_eq!(go(&dev, "http://localhost:3000/back", "login.example"), None, "how a sign-in page brings you back");
        assert_eq!(go(&dev, "http://localhost:4000/", "login.example"), Some(No::Closer));
        assert_eq!(go(&dev, "http://[::1]:4000/", "a.example"), Some(No::Closer));
        for address in ["file:///etc/passwd", "app://ui/index.html", "javascript:1", "data:text/html,x"] {
            assert_eq!(go(&dev, address, "localhost"), Some(No::Never), "{address}");
        }
        assert_eq!(web(&Trip { address: "https://b.example/", by: "a.example", window: true, clicked: false, ..Default::default() }), Err(No::Unasked));
        assert_eq!(web(&Trip { address: "about:blank", by: "a.example", window: true, clicked: true, ..Default::default() }), Ok(()));
    }

    #[test]
    fn says_why_and_where_in_few_words() {
        assert_eq!(failure(-1202, "x"), "The site’s security certificate is not valid, so the page was not opened.");
        assert_eq!(failure(-1004, "Could not connect to the server."), "The page did not load (Could not connect to the server).");
        assert_eq!(shown("https://example.com/a/b"), "example.com/a/b");
        assert!(!is_icon("aGVsbG8="));
        assert_eq!((kind_of(b"\xef\xbb\xbf <?xml version='1.0'?><SVG/>"), kind_of(b"<html>")), (Some("image/svg+xml"), None));
    }
}
