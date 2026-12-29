//! One WebView2: the system's engine with one page in it. It is made in its own time, so whatever is asked of it before that waits.
use super::{
    Main, menu,
    paint::Bitmap,
    profile::World,
    run::{key_pressed, root, soon, text},
    scene::{Node, What},
    window::Frame,
};
use crate::common::Place;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler, CallDevToolsProtocolMethodCompletedHandler,
    CursorChangedEventHandler, DevToolsProtocolEventReceivedEventHandler, FocusChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_COLOR, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_MOUSE_EVENT_KIND,
        COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, ICoreWebView2, ICoreWebView2CompositionController,
        ICoreWebView2CompositionController3, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Controller3, ICoreWebView2Environment,
    },
};
use windows::{
    Win32::{
        Foundation::{POINT, RECT},
        UI::WindowsAndMessaging::HCURSOR,
    },
    core::{HSTRING, Interface},
};

/// The world of our own scripts. A page sees nothing of it.
pub(super) const OWN: &str = "own";
/// How our scripts in a page reach the app: they say something, and the app keeps asking for what was said. The engine has its own way for this,
/// but a page can tell when that is on, and some websites then take the person for a robot. A frame uses the way of the whole page if it may.
pub(super) const WAY: &str = "(() => { const up = (() => { try { return self !== top && top.__say; } catch {} })();
  if (self !== top) { globalThis.__say = up || (() => {}); return; }
  const waits = new Map(); let said = [], wake, n = 0;
  globalThis.__say = (what, back) => { said.push([back ? ++n : 0, what]); if (back) waits.set(n, back); wake?.(); };
  globalThis.__answer = (id, well, text) => { const back = waits.get(id); waits.delete(id); back?.(well, text); };
  globalThis.__take = () => new Promise(yes => { wake?.(); wake = () => { const all = JSON.stringify(said); said = []; wake = undefined; yes(all); }; if (said.length) wake(); });
})();\n";
/// What every page tells about keys, before any other script. A shortcut of the app counts only when the page had no use for its key.
const KEYS: &str = "(() => { const say = globalThis.__say; let last = 0; addEventListener('keydown', e => { if (!e.isTrusted) return;
  if (e.timeStamp - last > 300) { last = e.timeStamp; say(['typed']); }
  if (e.ctrlKey || e.altKey || /^F\\d+$/.test(e.key)) setTimeout(() => say(['key', e.defaultPrevented]), 0); }, true); })();";
/// How long a page may think about a key that is also a shortcut of the app. One that hangs must not keep its own tab open.
const THINK: Duration = Duration::from_millis(250);

pub(super) struct Live {
    pub env: ICoreWebView2Environment,
    pub control: ICoreWebView2Controller,
    pub comp: ICoreWebView2CompositionController,
    pub core: ICoreWebView2,
}

type Job = Box<dyn FnOnce(&Rc<Web>, &Live)>;
type Setup = Rc<dyn Fn(&Rc<Web>, &Live)>;
type Got = Result<Value, String>;
/// Hears what scripts of ours say, each with a number if they wait for an answer.
type Ear = Rc<dyn Fn(&Rc<Web>, i64, Value)>;

enum Added {
    Native(String),
    World(String),
}

pub(super) struct Web {
    pub main: Main,
    me: Weak<Web>,
    pub world: Rc<World>,
    pub node: Node,
    live: RefCell<Option<Rc<Live>>>,
    asked: Cell<bool>,
    /// Done whenever the engine starts anew.
    setup: RefCell<Option<Setup>>,
    waiting: RefCell<VecDeque<Job>>,
    /// Scripts that are on their way. A page must not open before they are there.
    pending: Cell<usize>,
    added: RefCell<Vec<Added>>,
    frame: RefCell<Weak<Frame>>,
    awake: Cell<bool>,
    /// A picture is being taken, which needs a page that is drawn.
    posing: Cell<u32>,
    closing: Cell<bool>,
    /// Files that are still being saved. They end with the page, so it stays for them.
    pub saving: Cell<u32>,
    zoom: Cell<f64>,
    ground: Cell<COREWEBVIEW2_COLOR>,
    gap: RefCell<Option<Box<dyn Fn(f64, f64) -> bool>>>,
    types: Cell<bool>,
    touched: Cell<Option<Instant>>,
    /// When a tool last pressed a key here.
    played: Cell<Option<Instant>>,
    played_as_used: Cell<bool>,
    key: RefCell<Option<Rc<dyn Fn()>>>,
    /// The page's outermost frame, and our worlds in it.
    top: RefCell<String>,
    places: RefCell<HashMap<&'static str, i64>>,
    ears: RefCell<Vec<(&'static str, Ear)>>,
    /// How many pages have come. Whoever still asks an older one stops.
    nth: Cell<u32>,
}

thread_local! {
    static ALL: RefCell<Vec<Weak<Web>>> = const { RefCell::new(Vec::new()) };
    /// Pages that are closed, but still save something.
    static KEPT: RefCell<Vec<Rc<Web>>> = const { RefCell::new(Vec::new()) };
}

/// Ends all pages in good order. False if there are none.
pub(super) fn close_all() -> bool {
    let all: Vec<Rc<Web>> = ALL.with_borrow(|a| a.iter().filter_map(Weak::upgrade).collect());
    all.iter().filter(|w| w.end()).count() > 0
}

impl Web {
    /// `setup` gets the engine ready before the first page opens in it.
    pub fn new(main: Main, world: Rc<World>, ground: (u8, u8), setup: impl Fn(&Rc<Web>, &Live) + 'static) -> Rc<Self> {
        let web = Rc::new_cyclic(|me: &Weak<Web>| Self {
            main,
            me: me.clone(),
            world: world.clone(),
            node: Node::new(What::Page(me.clone())).expect("something to draw on"),
            live: RefCell::default(),
            asked: Cell::new(false),
            setup: RefCell::new(Some(Rc::new(setup))),
            waiting: RefCell::default(),
            pending: Cell::new(0),
            added: RefCell::default(),
            frame: RefCell::default(),
            awake: Cell::new(false),
            posing: Cell::new(0),
            closing: Cell::new(false),
            saving: Cell::new(0),
            zoom: Cell::new(1.),
            ground: Cell::new(shade(ground)),
            gap: RefCell::default(),
            types: Cell::new(true),
            touched: Cell::new(None),
            played: Cell::new(None),
            played_as_used: Cell::new(false),
            key: RefCell::default(),
            top: RefCell::default(),
            places: RefCell::default(),
            ears: RefCell::default(),
            nth: Cell::new(0),
        });
        ALL.with_borrow_mut(|a| {
            a.retain(|w| w.strong_count() > 0);
            a.push(web.me.clone());
        });
        world.holds(&web);
        web.start();
        web
    }

    fn start(self: &Rc<Self>) {
        if !self.closing.get() && !self.asked.replace(true) {
            let me = self.me.clone();
            self.world.view(self.main, self.ground.get(), move |made| {
                let Some(web) = me.upgrade().filter(|w| !w.closing.get()) else {
                    if let Ok((_, comp)) = made
                        && let Ok(control) = comp.cast::<ICoreWebView2Controller>()
                    {
                        let _ = unsafe { control.Close() };
                    }
                    return;
                };
                match made.and_then(|(env, comp)| web.made(env, comp).map_err(|e| e.message())) {
                    Ok(()) => web.go_on(),
                    Err(why) => {
                        eprintln!("a page could not be opened: {why}");
                        web.asked.set(false);
                    }
                }
            });
        }
    }

    fn made(self: &Rc<Self>, env: ICoreWebView2Environment, comp: ICoreWebView2CompositionController) -> windows::core::Result<()> {
        unsafe {
            let control: ICoreWebView2Controller = comp.cast()?;
            let live = Rc::new(Live { env, core: control.CoreWebView2()?, comp, control });
            live.comp.SetRootVisualTarget(&self.node.0.visual)?;
            super::scene::show_now();
            if let Ok(c) = live.control.cast::<ICoreWebView2Controller3>() {
                // The window says how fine its screen is.
                let _ = c.SetShouldDetectMonitorScaleChanges(false);
            }
            let mut token = 0;
            let me = self.me.clone();
            live.comp.add_CursorChanged(
                &CursorChangedEventHandler::create(Box::new(move |_, _| {
                    if let Some(frame) = me.upgrade().and_then(|w| w.frame()) {
                        frame.point();
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let me = self.me.clone();
            live.control.add_GotFocus(
                &FocusChangedEventHandler::create(Box::new(move |_, _| {
                    if let Some((web, frame)) = me.upgrade().and_then(|w| w.frame().map(|f| (w, f))) {
                        frame.focused(&web);
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let me = self.me.clone();
            live.control.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    let (Some(web), Some(args)) = (me.upgrade(), args) else { return Ok(()) };
                    let (mut kind, mut key) = (Default::default(), 0);
                    args.KeyEventKind(&mut kind)?;
                    args.VirtualKey(&mut key)?;
                    if matches!(kind, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN) {
                        web.touch();
                        key_pressed();
                        if let Some(frame) = web.frame()
                            && menu::pressed(&frame, key, Some(&web))
                        {
                            args.SetHandled(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.live.replace(Some(live.clone()));
            self.pending.set(0);
            self.added.take();
            self.places.take();
            self.top.take();
            // Without this the engine does not run scripts of ours in every new page.
            self.cdp(&live, "Page.enable", json!({}), |_| {});
            self.ears.take();
            self.script(&live, &format!("{WAY}{KEYS}"), Some(OWN));
            let setup = self.setup.borrow().clone();
            if let Some(f) = setup {
                f(self, &live);
            }
            let _ = live.control.SetZoomFactor(self.zoom.get());
            self.settle(self.frame());
            let (p, k) = self.node.0.now.get();
            self.fit(if p.width > 0. { p } else { Place { x: 0., y: 0., width: 1200., height: 800. } }, k);
            self.rest();
            // It was given the keyboard before it was there.
            if self.frame().is_some_and(|f| f.has_keyboard().is_some_and(|w| Rc::ptr_eq(&w, self)) && f.is_active()) {
                self.focus();
            }
        }
        Ok(())
    }

    /// The engine ended by itself. The next thing that is asked of this page starts it again.
    pub fn lost(&self) {
        self.live.take();
        self.asked.set(false);
        self.pending.set(0);
        self.waiting.borrow_mut().clear();
    }

    pub fn live(&self) -> Option<Rc<Live>> {
        self.live.borrow().clone()
    }

    /// Does this as soon as the engine is there and has all scripts, in the order in which it was asked.
    pub fn when(self: &Rc<Self>, job: impl FnOnce(&Rc<Web>, &Live) + 'static) {
        self.waiting.borrow_mut().push_back(Box::new(job));
        self.start();
        self.go_on();
    }

    fn go_on(self: &Rc<Self>) {
        while self.pending.get() == 0 {
            let Some(live) = self.live() else { return };
            let Some(job) = self.waiting.borrow_mut().pop_front() else { return };
            job(self, &live);
        }
    }

    /// Closes it, at the latest when nothing is being saved any more.
    pub fn close(self: &Rc<Self>) {
        self.waiting.borrow_mut().clear();
        if self.saving.get() > 0 {
            if !KEPT.with_borrow(|k| k.iter().any(|w| Rc::ptr_eq(w, self))) {
                KEPT.with_borrow_mut(|k| k.push(self.clone()));
            }
            self.rest();
            return;
        }
        // It may be in the middle of telling something, so it goes on the next turn.
        let web = self.clone();
        soon(self.main, move |_| {
            web.end();
        });
        KEPT.with_borrow_mut(|k| k.retain(|w| !Rc::ptr_eq(w, self)));
    }

    /// One file less is being saved.
    pub fn saved(self: &Rc<Self>) {
        self.saving.set(self.saving.get().saturating_sub(1));
        if KEPT.with_borrow(|k| k.iter().any(|w| Rc::ptr_eq(w, self))) {
            self.close();
        }
    }

    fn end(&self) -> bool {
        self.closing.set(true);
        self.setup.take();
        self.waiting.borrow_mut().clear();
        self.live.take().is_some_and(|live| unsafe { live.control.Close() }.is_ok())
    }

    pub fn frame(&self) -> Option<Rc<Frame>> {
        self.frame.borrow().upgrade()
    }

    /// Belongs to this window now, or to none.
    pub fn settle(&self, frame: Option<Rc<Frame>>) {
        self.frame.replace(frame.as_ref().map(Rc::downgrade).unwrap_or_default());
        if let Some(live) = self.live() {
            let _ = unsafe { live.control.SetParentWindow(frame.map_or(root(), |f| f.win)) };
        }
        self.rest();
    }

    /// Draws while it can be seen, and rests otherwise.
    pub fn rest(&self) {
        if let Some(live) = self.live() {
            let seen = self.node.seen() && self.frame().is_some_and(|f| f.visible());
            let _ = unsafe { live.control.SetIsVisible(seen || self.awake.get() || self.posing.get() > 0) };
        }
    }

    pub fn awake(&self, yes: bool) {
        self.awake.set(yes);
        self.rest();
    }

    /// Its place in the window, in pixels.
    pub fn fit(&self, to: Place, k: f64) {
        let Some(live) = self.live().filter(|_| to.width >= 1. && to.height >= 1.) else { return };
        let r = RECT { left: to.x as i32, top: to.y as i32, right: (to.x + to.width) as i32, bottom: (to.y + to.height) as i32 };
        unsafe {
            if let Ok(c) = live.control.cast::<ICoreWebView2Controller3>() {
                let _ = c.SetRasterizationScale(k);
            }
            let _ = live.control.SetBounds(r);
        }
    }

    /// The window has moved, which matters for the lists that a page opens.
    pub fn moved(&self) {
        if let Some(live) = self.live() {
            let _ = unsafe { live.control.NotifyParentWindowPositionChanged() };
        }
    }

    pub fn focus(&self) {
        if let Some(live) = self.live() {
            let _ = unsafe { live.control.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    pub fn types(&self) -> bool {
        self.types.get()
    }

    pub fn set_types(&self, yes: bool) {
        self.types.set(yes);
    }

    /// Lets the mouse through where this says no.
    pub fn takes_only(&self, f: impl Fn(f64, f64) -> bool + 'static) {
        self.gap.replace(Some(Box::new(f)));
    }

    pub fn takes(&self, x: f64, y: f64) -> bool {
        self.gap.borrow().as_ref().is_none_or(|f| f(x, y))
    }

    pub fn cursor(&self) -> Option<HCURSOR> {
        let (live, mut cursor) = (self.live()?, HCURSOR::default());
        unsafe { live.comp.Cursor(&mut cursor) }.ok()?;
        Some(cursor)
    }

    pub fn mouse(&self, what: COREWEBVIEW2_MOUSE_EVENT_KIND, keys: COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS, data: u32, at: POINT) {
        if let Some(live) = self.live() {
            let _ = unsafe { live.comp.SendMouseInput(what, keys, data, at) };
        }
    }

    pub fn drops(&self) -> Option<ICoreWebView2CompositionController3> {
        self.live()?.comp.cast().ok()
    }

    /// The person clicked or typed here.
    pub fn touch(&self) {
        self.touched.set(Some(Instant::now()));
    }

    pub fn touched(&self) -> Option<Instant> {
        self.touched.get()
    }

    pub fn zoom(&self, to: f64) {
        self.zoom.set(to);
        if let Some(live) = self.live() {
            let _ = unsafe { live.control.SetZoomFactor(to) };
        }
    }

    pub fn zoomed(&self) -> f64 {
        self.zoom.get()
    }

    /// What is behind a page that has not drawn anything yet, from black (0) to white (255), and how solid that is.
    pub fn ground(&self, to: (u8, u8)) {
        self.ground.set(shade(to));
        if let Some(control) = self.live().and_then(|l| l.control.cast::<ICoreWebView2Controller2>().ok()) {
            let _ = unsafe { control.SetDefaultBackgroundColor(self.ground.get()) };
        }
    }

    /// Asks the engine for something by its developer tools' language.
    pub fn cdp(&self, live: &Live, method: &str, with: Value, done: impl FnOnce(Got) + 'static) {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |how, answer| {
            let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
            done(match how {
                Ok(()) => Ok(answer),
                Err(e) => Err(answer["message"].as_str().map_or_else(|| e.message(), str::to_string)),
            });
            Ok(())
        }));
        let _ = unsafe { live.core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(with.to_string()), &handler) };
    }

    /// Hears something that the engine tells in that language.
    pub fn told(self: &Rc<Self>, live: &Live, event: &str, f: impl Fn(&Rc<Web>, Value) + 'static) {
        let me = self.me.clone();
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            if let (Some(web), Some(args)) = (me.upgrade(), args) {
                let said = text(|t| unsafe { args.ParameterObjectAsJson(t) });
                f(&web, serde_json::from_str(&said).unwrap_or_default());
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            if let Ok(ear) = live.core.GetDevToolsProtocolEventReceiver(&HSTRING::from(event)) {
                let _ = ear.add_DevToolsProtocolEventReceived(&handler, &mut token);
            }
        }
    }

    /// Runs a script in every page from the next one on, before the page's own.
    pub fn script(self: &Rc<Self>, live: &Live, words: &str, world: Option<&'static str>) {
        self.pending.set(self.pending.get() + 1);
        let me = self.me.clone();
        let there = move |what: Option<Added>| {
            if let Some(web) = me.upgrade() {
                web.added.borrow_mut().extend(what);
                web.pending.set(web.pending.get().saturating_sub(1));
                web.go_on();
            }
        };
        match world {
            Some(world) => self.cdp(live, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": words, "worldName": world }), move |got| {
                there(got.ok().and_then(|v| Some(Added::World(v["identifier"].as_str()?.into()))));
            }),
            None => {
                let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                    there(Some(Added::Native(id)));
                    Ok(())
                }));
                let _ = unsafe { live.core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(words), &handler) };
            }
        }
    }

    /// Forgets the scripts of ours, except the first one that hears the keys.
    pub fn unscript(&self, live: &Live) {
        let mut first = true;
        for one in self.added.take() {
            match one {
                Added::Native(id) => _ = unsafe { live.core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) },
                Added::World(_) if first => {
                    first = false;
                    self.added.borrow_mut().push(one);
                }
                Added::World(id) => self.cdp(live, "Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": id }), |_| {}),
            }
        }
    }

    /// Another page is here, and our worlds in the last one are gone.
    pub fn came(self: &Rc<Self>) {
        self.places.take();
        self.nth.set(self.nth.get().wrapping_add(1));
        let worlds: Vec<_> = self.ears.borrow().iter().map(|e| e.0).collect();
        for world in worlds {
            self.listen(world, self.nth.get(), 5);
        }
    }

    /// Hears what our scripts in this world of ours say, in every page from the next one on.
    pub fn hear(&self, world: &'static str, f: impl Fn(&Rc<Web>, i64, Value) + 'static) {
        self.ears.borrow_mut().push((world, Rc::new(f)));
    }

    /// Asks for what was said, which is answered as soon as there is something, and then asks again.
    fn listen(self: &Rc<Self>, world: &'static str, nth: u32, tries: u32) {
        let Some(live) = self.live().filter(|_| self.nth.get() == nth) else { return };
        let me = self.me.clone();
        let heard = move |got: Result<String, String>| {
            let Some(web) = me.upgrade() else { return };
            let ear = web.ears.borrow().iter().find(|e| e.0 == world).map(|e| e.1.clone());
            match (got, ear) {
                (Ok(all), Some(ear)) => {
                    web.listen(world, nth, 5);
                    for one in serde_json::from_str::<Vec<(i64, Value)>>(&all).unwrap_or_default() {
                        ear(&web, one.0, one.1);
                    }
                }
                // The page is only just coming, or there is none of ours in it.
                (Err(_), Some(_)) if tries > 0 => {
                    let me = web.me.clone();
                    super::run::wait(web.main, Duration::from_millis(150), move |_| {
                        if let Some(web) = me.upgrade() {
                            web.listen(world, nth, tries - 1);
                        }
                    });
                }
                _ => {}
            }
        };
        self.evaluate(&live, Some(world), "__take()".into(), true, false, Box::new(heard));
    }

    /// The answer to what a script of ours has said.
    pub fn answer(self: &Rc<Self>, world: &'static str, id: i64, well: bool, text: &str) {
        self.eval(Some(world), format!("(__answer({id}, {well}, {}), '')", json!(text)), false, |_| {});
    }

    /// Runs a piece of script in the page, in its own world or in one of ours, and gives the text it ends with.
    pub fn eval(self: &Rc<Self>, world: Option<&'static str>, words: String, wait: bool, done: impl FnOnce(Result<String, String>) + 'static) {
        self.when(move |web, live| web.evaluate(live, world, words, wait, true, Box::new(done)));
    }

    fn evaluate(
        self: &Rc<Self>,
        live: &Live,
        world: Option<&'static str>,
        words: String,
        wait: bool,
        again: bool,
        done: Box<dyn FnOnce(Result<String, String>)>,
    ) {
        let ask = move |web: &Rc<Web>, live: &Live, place: Option<i64>| {
            let mut with = json!({ "expression": words, "awaitPromise": wait, "returnByValue": true });
            if let Some(id) = place {
                with["contextId"] = id.into();
            }
            let me = web.me.clone();
            web.cdp(live, "Runtime.evaluate", with, move |got| match got {
                // The page has changed since we last looked.
                Err(why) if again && world.is_some() && why.contains("context") => {
                    if let Some(web) = me.upgrade() {
                        web.places.take();
                        if let Some(live) = web.live() {
                            return web.evaluate(&live, world, words, wait, false, done);
                        }
                    }
                    done(Err(why));
                }
                Err(why) => done(Err(why)),
                Ok(v) => {
                    let wrong = &v["exceptionDetails"];
                    let said = |v: &Value| v.as_str().and_then(|s| s.lines().next()).map(str::to_string);
                    done(match v["result"]["value"].as_str() {
                        _ if wrong.is_object() => {
                            let what = &wrong["exception"];
                            Err(said(&what["description"]).or(said(&what["value"])).or(said(&wrong["text"])).unwrap_or_else(|| "it failed".into()))
                        }
                        Some(text) => Ok(text.into()),
                        None => Err("no answer".into()),
                    });
                }
            });
        };
        let Some(name) = world else { return ask(self, live, None) };
        if let Some(id) = self.places.borrow().get(name).copied() {
            return ask(self, live, Some(id));
        }
        self.in_top(live, move |web, live, top| {
            let me = web.me.clone();
            web.cdp(live, "Page.createIsolatedWorld", json!({ "frameId": top, "worldName": name }), move |got| {
                let Some((web, live)) = me.upgrade().and_then(|w| w.live().map(|l| (w, l))) else { return };
                let id = got.ok().and_then(|v| v["executionContextId"].as_i64());
                if let Some(id) = id {
                    web.places.borrow_mut().insert(name, id);
                }
                // Without a place of ours it fails, and never runs in the page's own world instead.
                ask(&web, &live, Some(id.unwrap_or(-1)));
            });
        });
    }

    fn in_top(self: &Rc<Self>, live: &Live, then: impl FnOnce(&Rc<Web>, &Live, String) + 'static) {
        let known = self.top.borrow().clone();
        if !known.is_empty() {
            return then(self, live, known);
        }
        let me = self.me.clone();
        self.cdp(live, "Page.getFrameTree", json!({}), move |got| {
            let Some((web, live)) = me.upgrade().and_then(|w| w.live().map(|l| (w, l))) else { return };
            let id = got.ok().and_then(|v| v["frameTree"]["frame"]["id"].as_str().map(str::to_string)).unwrap_or_default();
            web.top.replace(id.clone());
            then(&web, &live, id);
        });
    }

    /// What our own script tells about the keys. True if it was that.
    pub fn heard_key(&self, said: &Value) -> bool {
        match said[0].as_str() {
            Some("typed") => {
                // A tool types here too, and that is not the person.
                if self.played.get().is_none_or(|t| t.elapsed() > Duration::from_millis(600)) {
                    self.touch();
                    key_pressed();
                }
                true
            }
            Some("key") => {
                if let Some(act) = self.key.take().filter(|_| said[1] != true) {
                    soon(self.main, move |_| act());
                }
                true
            }
            _ => false,
        }
    }

    /// The page gets this key first. If it has no use for it, this is done.
    pub fn offer(self: &Rc<Self>, act: Rc<dyn Fn()>) {
        self.key.replace(Some(act.clone()));
        let me = self.me.clone();
        super::run::wait(self.main, THINK, move |_| {
            if let Some(web) = me.upgrade() {
                let mine = web.key.borrow().as_ref().is_some_and(|k| Rc::ptr_eq(k, &act));
                if mine && let Some(act) = web.key.take() {
                    act();
                }
            }
        });
    }

    /// A tool is about to use the page. It behaves as if it were the one that is used, also when it is not.
    pub fn play(self: &Rc<Self>, live: &Live) {
        self.played.set(Some(Instant::now()));
        if self.frame().is_some_and(|f| f.has_keyboard().is_some_and(|w| Rc::ptr_eq(&w, self)) && super::window::any_active())
            || self.played_as_used.replace(true)
        {
            return;
        }
        self.cdp(live, "Emulation.setFocusEmulationEnabled", json!({ "enabled": true }), |_| {});
        self.played_out();
    }

    fn played_out(self: &Rc<Self>) {
        let me = self.me.clone();
        super::run::wait(self.main, Duration::from_secs(3), move |_| {
            let Some(web) = me.upgrade() else { return };
            if web.played.get().is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                return web.played_out();
            }
            web.played_as_used.set(false);
            if let Some(live) = web.live() {
                web.cdp(&live, "Emulation.setFocusEmulationEnabled", json!({ "enabled": false }), |_| {});
            }
        });
    }

    /// Does what this word of an editor means, in whatever has the keyboard in the page.
    pub fn edit(self: &Rc<Self>, command: &'static str) {
        self.when(move |web, live| {
            web.played.set(Some(Instant::now()));
            web.cdp(live, "Input.dispatchKeyEvent", json!({ "type": "rawKeyDown", "key": "Unidentified", "commands": [command] }), |_| {});
            web.cdp(live, "Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": "Unidentified" }), |_| {});
        });
    }

    /// The page's picture and how many of its pixels go into a point of this view. With a part that reaches beyond what is seen, it is a picture of just that part.
    pub fn picture(self: &Rc<Self>, beyond: Option<Place>, done: impl FnOnce(Option<Bitmap>, f64) + 'static) {
        self.posing.set(self.posing.get() + 1);
        self.when(move |web, live| {
            web.rest();
            let me = web.me.clone();
            let end = move |got: Got| {
                let Some(web) = me.upgrade() else { return done(None, 1.) };
                web.posing.set(web.posing.get().saturating_sub(1));
                web.rest();
                let bytes = got.ok().and_then(|v| BASE64_STANDARD.decode(v["data"].as_str()?).ok());
                let picture = bytes.and_then(|b| Bitmap::open(&b));
                let wide = beyond.map_or(web.node.size().0, |p| p.width);
                let k = picture.as_ref().filter(|_| wide > 0.).map_or(1., |p| f64::from(p.wide) / wide);
                done(picture, k);
            };
            let Some(part) = beyond else {
                return web.cdp(live, "Page.captureScreenshot", json!({ "format": "png" }), end);
            };
            let me = web.me.clone();
            web.cdp(live, "Page.getLayoutMetrics", json!({}), move |got| {
                let Some((web, live)) = me.upgrade().and_then(|w| w.live().map(|l| (w, l))) else { return end(Err(String::new())) };
                let seen = got.unwrap_or_default()["cssVisualViewport"].clone();
                let (left, top, zoom) = (seen["pageX"].as_f64().unwrap_or(0.), seen["pageY"].as_f64().unwrap_or(0.), web.zoomed());
                let clip = json!({ "x": left + part.x / zoom, "y": top + part.y / zoom, "width": part.width / zoom, "height": part.height / zoom, "scale": 1 });
                web.cdp(&live, "Page.captureScreenshot", json!({ "format": "png", "captureBeyondViewport": true, "clip": clip }), end);
            });
        });
    }
}

fn shade((bright, solid): (u8, u8)) -> COREWEBVIEW2_COLOR {
    COREWEBVIEW2_COLOR { A: solid, R: bright, G: bright, B: bright }
}
