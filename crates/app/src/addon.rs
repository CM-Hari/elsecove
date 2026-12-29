//! Room for one add-on. The app is complete without it, and nothing here does anything when there is none.
//!
//! An add-on can give each connected server a view of its own, in front of its tabs. It is a program of its own that calls `app::run` with its add-on,
//! so a finished app never looks for one on the disk. docs/add-ons.md explains the parts, and examples/sample.rs is the smallest one.
use crate::{
    app::{Answer as Told, App, How, on_app, with},
    screens,
    server::WORK,
    shell::{Said, Shell},
};
use base::machine::Machine;
use engine::{Files, Layer, Own, Place, Question, Reply, View, later, on_main, soon};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

/// Stands for the add-on where a space remembers which tab is in front. Tabs begin at 1.
pub const EXTRA: u32 = 0;

pub type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A button on the start page of a server.
#[derive(Clone)]
pub struct Button {
    pub id: String,
    pub name: String,
    /// The address of a picture, such as `app://sample/dot.svg`.
    pub picture: String,
}

/// How an add-on appears.
#[derive(Clone)]
pub struct About {
    /// Its pages are app://<host>/…
    pub host: &'static str,
    /// Shown in the sidebar, the View menu and the window's title.
    pub name: String,
    /// The shortcut as the menu wants it, such as `shift+cmd+d`, and as people read it, such as `⇧⌘D`.
    pub keys: &'static str,
    pub hint: String,
    pub start: Vec<Button>,
}

/// Everything here happens on the main thread, one thing at a time. What takes long belongs in `Browser::after` or in a task that reports through `Post`.
pub trait AddOn {
    fn about(&self) -> About;
    /// The files of its pages. `index.html` is opened for each server.
    fn files(&self) -> Files;
    /// Another host, whose pages its own page may show in a frame, such as `app://<host>/index.html`. They get no bridge, so a document that somebody else made can be read there.
    fn frame(&self) -> Option<(&'static str, Files)> {
        None
    }
    /// The view of a server was made.
    fn opened(&mut self, _app: &mut Browser, _server: &str) {}
    /// A page asked for something with `bridge.act(what, data)`.
    fn heard(&mut self, _app: &mut Browser, _server: &str, what: &str, _data: &Value, answer: Answer) {
        answer.refuse(&format!("not known: {what}"));
    }
    /// Something arrived that was sent with `Post`.
    fn came(&mut self, _app: &mut Browser, _server: &str, _what: &str, _data: &Value) {}
    /// A button of the start page was pressed. The view is there by now.
    fn pressed(&mut self, _app: &mut Browser, _server: &str, _button: &str) {}
    /// The view of this server is in front now, or none is.
    fn shown(&mut self, _app: &mut Browser, _server: Option<&str>) {}
    /// The colour or icon of a space has changed.
    fn looks(&mut self, _app: &mut Browser, _server: &str) {}
    /// The connection of this server was lost, or it is back.
    fn moved(&mut self, _app: &mut Browser, _server: &str, _up: bool) {}
    /// The view is gone, because the server was disconnected or removed.
    fn closed(&mut self, _server: &str) {}
    /// Whether the view fills the window.
    fn full(&self, _server: &str) -> bool {
        false
    }
    /// How many documents are not saved in this view. You are asked before it closes.
    fn unsaved(&self, _server: &str) -> usize {
        0
    }
    /// The app ends. It waits for this, but no longer than five seconds.
    fn stop(&mut self) -> Option<Work> {
        None
    }
}

/// A page waits for this answer.
pub struct Answer(Reply);

impl Answer {
    pub fn send(self, value: &Value) {
        self.0.send(&value.to_string());
    }

    /// The page's promise fails with this reason.
    pub fn refuse(self, why: &str) {
        self.0.refuse(why);
    }
}

/// Tells the add-on something from any thread.
#[derive(Clone)]
pub struct Post(String);

impl Post {
    pub fn send(&self, what: impl Into<String>, data: Value) {
        let (server, what) = (self.0.clone(), what.into());
        on_main(move |_| {
            on_app(|a| {
                if a.extra.as_ref().is_some_and(|x| x.pages.contains_key(&server)) {
                    a.extra_does(|it, app| it.came(app, &server, &what, &data));
                }
            });
        });
    }
}

/// What the app does for an add-on.
pub struct Browser<'a>(&'a mut App);

impl Browser<'_> {
    /// What the add-on keeps for a server, between two starts too.
    pub fn kept(&self, server: &str) -> Option<&Value> {
        self.0.store.now.spaces.get(server)?.rest.get("extra")
    }

    pub fn keep(&mut self, server: &str, value: Value) {
        if let Some(space) = self.0.store.now.spaces.get_mut(server) {
            space.rest.insert("extra".into(), value);
            self.0.push();
        }
    }

    /// Hue, tone and icon of a space.
    pub fn look(&self, server: &str) -> (f64, f64, String) {
        self.0.look_of(server)
    }

    /// The machine, over the connection that the app already has. Nothing while it is not connected.
    pub fn machine(&self, server: &str) -> Option<Arc<dyn Machine>> {
        self.0.way_through(server).map(|w| w.1)
    }

    /// Whether the server is connected at this moment.
    pub fn up(&self, server: &str) -> bool {
        self.0.status_of(server) == "up"
    }

    /// Starts a shell on the server, over the same connection. `tell` is called from another thread, so it usually passes things on with `Post`.
    pub fn shell(&self, server: &str, size: (u16, u16), tell: impl Fn(Said) + Send + Sync + 'static) -> Result<Shell, String> {
        let link = self.0.servers.get(server).filter(|s| s.status == "up").and_then(|s| s.link.clone()).ok_or("the server is not connected")?;
        Shell::start(Some(&link), size, tell)
    }

    /// Asks where to put a file on this computer, and starts in Downloads. A test is not asked: it goes into the folder of the test.
    pub fn save_as(&self, name: &str, done: impl Fn(&mut Browser, Option<PathBuf>) + 'static) {
        let name = Path::new(name).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let done = move |to: Option<PathBuf>| {
            on_app(|a| done(&mut Browser(a), to.clone()));
        };
        if self.0.passing {
            let to = self.0.folder.join(&name);
            return soon(self.0.main, move |_| done(Some(to.clone())));
        }
        engine::save_as(self.0.main, None, &name, downloads().as_deref(), done);
    }

    /// Asks for a folder on this computer, and starts in Downloads. A test is not asked: it gets the folder of the test.
    pub fn choose_folder(&self, done: impl Fn(&mut Browser, Option<PathBuf>) + 'static) {
        let done = move |to: Option<PathBuf>| {
            on_app(|a| done(&mut Browser(a), to.clone()));
        };
        if self.0.passing {
            let to = self.0.folder.clone();
            return soon(self.0.main, move |_| done(Some(to.clone())));
        }
        engine::choose_folder(self.0.main, None, downloads().as_deref(), done);
    }

    /// A message with a button that shows a file of this computer in its folder.
    pub fn toast_file(&self, text: &str, path: &Path) {
        self.0.toast(text, Some(json!({ "label": "Show", "act": "reveal", "data": path.to_string_lossy() })));
    }

    /// Opens a tab in the space of that server. A port that no one has allowed yet is asked about.
    pub fn open(&mut self, server: &str, url: &str) {
        self.0.open(url, How { fresh: true, space: Some(server.into()), ..How::default() });
    }

    /// Tells the page of a server something. It hears it with `bridge.onEvent`. What comes before the page is loaded waits for it.
    pub fn tell(&mut self, server: &str, what: &str, data: &Value) {
        let Some(page) = self.0.extra.as_mut().and_then(|x| x.pages.get_mut(server)) else { return };
        let script = format!("hear.event({},{data})", json!(what));
        match &mut page.early {
            Some(early) => early.push(script),
            None => page.view.script(&script),
        }
    }

    /// Answers a page when work on another thread is done.
    pub fn after(&mut self, answer: Answer, work: impl Future<Output = Result<Value, String>> + Send + 'static) {
        let id = self.0.hold(answer.0);
        WORK.spawn(async move {
            let done = work.await;
            on_main(move |_| {
                on_app(|a| match (a.waiting.remove(&id), done) {
                    (Some(reply), Ok(value)) => reply.send(&value.to_string()),
                    (Some(reply), Err(why)) => reply.refuse(&why),
                    (None, _) => {}
                });
            });
        });
    }

    pub fn post(&self, server: &str) -> Post {
        Post(server.into())
    }

    /// Something that you show has changed, `full` or `unsaved` for example.
    pub fn changed(&mut self) {
        self.0.push();
    }

    pub fn toast(&self, text: &str) {
        self.0.toast(text, None);
    }

    /// Goes back to the tabs.
    pub fn leave(&mut self, server: &str) {
        let a = &mut *self.0;
        if a.front.get(server) == Some(&EXTRA) {
            let tab = a.in_space(server).into_iter().find(|&i| a.tabs[i].view.is_some()).map(|i| a.tabs[i].id);
            match tab {
                Some(id) => a.front.insert(server.into(), id),
                None => a.front.remove(server),
            };
            a.push();
        }
    }
}

fn downloads() -> Option<PathBuf> {
    std::env::home_dir().map(|h| h.join("Downloads"))
}

/// Says that a page is loaded and its scripts have run.
const HERE_NOW: &str = "addEventListener('DOMContentLoaded', () => webkit.messageHandlers.app.postMessage('[\"here\"]'));";

struct Page {
    view: View,
    /// What it has to be told once it is loaded.
    early: Option<Vec<String>>,
}

/// The add-on as the app keeps it.
pub struct Extra {
    /// Not there while it is doing something, so that it cannot be called from inside itself.
    it: Option<Box<dyn AddOn>>,
    pub about: About,
    files: Files,
    frame: Option<(&'static str, Files)>,
    pages: IndexMap<String, Page>,
    shown: Option<String>,
    /// It fills the window now.
    wide: bool,
}

impl Extra {
    /// Nothing if it wants the name of one of the app's own pages.
    pub fn new(it: Box<dyn AddOn>) -> Option<Self> {
        let (about, files, frame) = (it.about(), it.files(), it.frame());
        if ["ui", "term", "device"].contains(&about.host) {
            eprintln!("The add-on did not start: {} belongs to the app", about.host);
            return None;
        }
        Some(Self { it: Some(it), about, files, frame, pages: IndexMap::new(), shown: None, wide: false })
    }

    /// Its pictures, for the start page.
    pub fn pictures(&self) -> engine::Beside {
        let (host, files) = (self.about.host, self.files.clone());
        Rc::new(move |h, path| (h == host).then(|| files(path)).flatten())
    }
}

impl App {
    fn extra_does<T>(&mut self, f: impl FnOnce(&mut dyn AddOn, &mut Browser) -> T) -> Option<T> {
        let mut it = self.extra.as_mut()?.it.take()?;
        let out = f(&mut *it, &mut Browser(self));
        if let Some(x) = &mut self.extra {
            x.it = Some(it);
        }
        Some(out)
    }

    /// The add-on's view, if it is what you look at.
    pub fn extra_view(&self) -> Option<&View> {
        self.extra.as_ref()?.pages.get(&self.space).filter(|_| self.front.get(&self.space) == Some(&EXTRA)).map(|p| &p.view)
    }

    pub fn on_extra(&self) -> bool {
        self.extra_view().is_some()
    }

    /// Whether it takes the whole window now.
    pub fn extra_fills(&self) -> bool {
        let full = |x: &Extra| x.it.as_ref().map_or(x.wide, |it| it.full(&self.space));
        self.on_extra() && self.prompted().is_null() && self.extra.as_ref().is_some_and(full)
    }

    pub fn extra_state(&self) -> Value {
        let Some(x) = &self.extra else { return Value::Null };
        let start: Vec<Value> = x.about.start.iter().map(|b| json!({ "id": b.id, "name": b.name, "picture": b.picture })).collect();
        let mut state = json!({ "name": x.about.name, "keys": x.about.keys, "hint": crate::screens::signs(&x.about.hint), "on": self.on_extra() });
        if !start.is_empty() {
            state["start"] = json!(start);
        }
        state
    }

    /// Opens the add-on in front of a server's tabs, and connects first if it has to.
    pub fn open_extra(&mut self, name: &str, what: &str) {
        let Some((title, host, files, frame)) = self.extra.as_ref().map(|x| (x.about.name.clone(), x.about.host, x.files.clone(), x.frame.clone())) else {
            return;
        };
        if !self.store.now.order.iter().any(|n| n == name) {
            return;
        }
        if self.is_local(name) {
            return self.toast(&format!("{title} belongs to a server. Connect to one first."), None);
        }
        if self.space != name {
            self.enter(name);
        }
        if self.status_of(name) != "up" {
            let (server, what) = (name.to_string(), what.to_string());
            return self.when_up(
                name,
                Box::new(move |a, up| {
                    if up.is_ok() {
                        a.open_extra(&server, &what)
                    }
                }),
            );
        }
        if self.extra.as_ref().is_some_and(|x| !x.pages.contains_key(name)) {
            let server = name.to_string();
            let heard = Rc::new(move |text: String, reply: Reply| {
                with(|a| a.extra_heard(&server, &text, reply));
            });
            let view = View::own(self.main, Own { host, script: Cow::Owned(screens::script(host) + HERE_NOW), files, beside: None, frame, heard });
            view.round(10.);
            view.awake(self.passing);
            view.hide(true);
            self.window.add(&view);
            self.order = None;
            if let Some(x) = &mut self.extra {
                x.pages.insert(name.into(), Page { view, early: Some(Vec::new()) });
            }
            self.extra_does(|it, app| it.opened(app, name));
        }
        self.front.insert(name.into(), EXTRA);
        if !what.is_empty() {
            self.extra_does(|it, app| it.pressed(app, name, what));
        }
        self.home_rev += 1;
        self.push();
        later(Duration::from_millis(60), |_| {
            on_app(|a| {
                if !a.raised {
                    a.focus();
                }
            });
        });
    }

    fn extra_heard(&mut self, server: &str, text: &str, reply: Reply) {
        let Ok(Value::Array(parts)) = serde_json::from_str(text) else { return reply.refuse("not understood") };
        let (what, data) = (parts.first().and_then(Value::as_str).unwrap_or_default(), parts.get(1).unwrap_or(&Value::Null));
        match what {
            "drag" => self.window.drag(self.main),
            "zoom" => self.window.zoom(),
            "here" => {
                if let Some(page) = self.extra.as_mut().and_then(|x| x.pages.get_mut(server)) {
                    page.early.take().into_iter().flatten().for_each(|s| page.view.script(&s));
                }
            }
            "trouble" => eprintln!("The add-on's page reports: {}", data.as_str().unwrap_or_default()),
            _ => {
                self.extra_does(|it, app| it.heard(app, server, what, data, Answer(reply)));
            }
        }
    }

    /// The server is not connected any more, or it was removed.
    pub fn shut_extra(&mut self, name: &str) {
        let Some(x) = self.extra.as_mut().filter(|x| x.pages.contains_key(name)) else { return };
        x.pages.shift_remove(name);
        self.order = None;
        if self.front.get(name) == Some(&EXTRA) {
            self.front.remove(name);
        }
        self.extra_does(|it, _| it.closed(name));
    }

    /// Closing a view throws away what is not saved in it, so that is asked about first. Without a name it is about all of them.
    pub fn when_let_go(&mut self, name: Option<&str>, then: impl Fn(&mut App) + 'static) {
        let Some((n, title)) = self.extra.as_ref().map(|x| (x.unsaved(name), x.about.name.clone())).filter(|x| x.0 > 0) else { return then(self) };
        let text = if n == 1 { format!("A document in {title} is not saved.") } else { format!("{n} documents in {title} are not saved.") };
        let q = Question {
            text: &text,
            detail: "If you go on, their changes are lost.",
            buttons: &["Keep working", "Discard changes"],
            usual: 0,
            escape: 0,
            warning: true,
        };
        self.question(&q, move |n| {
            if n == 1 {
                on_app(&then);
            }
        });
    }

    /// Whether the app may end now. If not, it asks, and ends after a yes.
    pub fn may_end(&mut self) -> bool {
        if self.sure || self.extra.as_ref().is_none_or(|x| x.unsaved(None) == 0) {
            return true;
        }
        self.when_let_go(None, |a| {
            a.sure = true;
            soon(a.main, engine::quit);
        });
        false
    }

    /// Puts the add-on's view where the page would be, or over everything, and hides the others.
    pub fn place_extra(&mut self, at: Place, wide: bool) {
        let front = self.on_extra().then(|| self.space.clone());
        let Some(x) = &mut self.extra else { return };
        for (name, Page { view, .. }) in &x.pages {
            let show = front.as_ref() == Some(name);
            if show {
                view.round(if wide { 0. } else { 10. });
                self.window.place(view, at);
            }
            view.hide(!show);
        }
        if x.wide != wide {
            x.wide = wide;
            self.window.show_buttons(!wide);
        }
        if x.shown != front && x.it.is_some() {
            x.shown.clone_from(&front);
            self.extra_does(|it, app| it.shown(app, front.as_deref()));
        }
    }

    pub fn extra_looks(&mut self, name: &str) {
        self.extra_does(|it, app| it.looks(app, name));
    }

    pub fn extra_moved(&mut self, name: &str, up: bool) {
        if self.extra.as_ref().is_some_and(|x| x.pages.contains_key(name)) {
            self.extra_does(|it, app| it.moved(app, name, up));
        }
    }

    /// The end of the app.
    pub fn end_extra(&mut self) {
        let Some(mut x) = self.extra.take() else { return };
        if let Some(work) = x.it.as_mut().and_then(|it| it.stop()) {
            let _ = WORK.block_on(async { tokio::time::timeout(Duration::from_secs(5), work).await });
        }
    }

    pub fn act_on_extra(&mut self, kind: &str, d: &Value) -> Option<Result<Told, String>> {
        if kind != "extra" {
            return None;
        }
        self.open_extra(&self.space.clone(), d.as_str().unwrap_or_default());
        Some(Ok(None))
    }

    /// For tests: this letter with the command key, pressed in what you look at.
    pub fn shortcut(&self, letter: &str) {
        let page = self.current().and_then(|i| self.tabs[i].view.as_ref());
        page.or(self.extra_view()).unwrap_or(&self.ui).shortcut(self.main, letter);
    }

    /// Asks the page of the add-on something, for tests.
    pub fn ask_extra(&self, script: &str) {
        let what = script.to_string();
        match self.extra_view() {
            Some(view) => view.ask(script, move |r| println!("add-on: {what} -> {r:?}")),
            None => println!("add-on: nothing in front"),
        }
    }
}

impl Extra {
    fn unsaved(&self, name: Option<&str>) -> usize {
        let Some(it) = &self.it else { return 0 };
        self.pages.keys().filter(|n| name.is_none_or(|name| *n == name)).map(|n| it.unsaved(n)).sum()
    }
}
