//! Phone windows. A tab can have one: a window with nothing in it but the phone and a small bar, which shows the same site with the same logins.
//! The two stay in step. Whichever you used last leads, and the other opens what it opens.
use crate::{
    ai::Mark,
    app::{App, How, on_app, with},
    pages::{capital, failure, target},
    screens,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use engine::{Drawing, Dress, Happened, Item, Layer, Look, Main, No, Own, Place, Reply, Said, Shot, Site, View, Window, later, soon};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};
use tools::{
    address::{is_local, port_of, to_url},
    devices::{self as list, BROWSERS, Browser, Button, Device, Layout, Os, agent, arrange, edges, folded, offers, suited},
};
use url::Url;

// The bar and the gap under it must match screens/device/device.js. PAD is room for the shadow and the buttons, EDGE the least distance to the edge of your screen.
const BAR: f64 = 44.;
const AIR: f64 = 10.;
const PAD: f64 = 34.;
const EDGE: f64 = 12.;
const LEAST: f64 = 392.;
const STEPS: [f64; 10] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1., 1.25, 1.5, 2.];
/// What the Action button can be set to. Holding it does the thing.
const ACTIONS: [(&str, &str); 5] = [("silent", "Silent mode"), ("dark", "Dark mode"), ("shot", "Save a picture"), ("turn", "Rotate"), ("reload", "Reload")];
/// Tests work out of sight, this far from every screen.
const ASIDE: f64 = 30000.;
/// What a page keeps for one tab only.
const KEPT: &str = "JSON.stringify([location.origin, JSON.stringify(Object.entries(sessionStorage))])";

/// The device as it is held now.
#[derive(Clone, PartialEq)]
struct Held {
    model: &'static Device,
    browser: Browser,
    turned: bool,
    dark: bool,
}

type Then = Box<dyn FnOnce(&mut App)>;

thread_local! { static WATCHING: Cell<bool> = const { Cell::new(false) }; }

/// How big the window has to be, and the phone in it.
#[derive(Clone, Copy, Default, PartialEq)]
struct Size {
    k: f64,
    bar: f64,
    seen: (f64, f64),
    width: f64,
    height: f64,
    real: bool,
}

/// A part of the window that is not see-through: a rectangle with round corners.
#[derive(Clone, Copy, Default)]
struct Shape {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}

impl Shape {
    fn hit(&self, x: f64, y: f64) -> bool {
        let (r, right, low) = (self.r, self.x + self.w, self.y + self.h);
        let dx = (self.x + r - x).max(0.).max(x - (right - r));
        let dy = (self.y + r - y).max(0.).max(y - (low - r));
        x >= self.x && y >= self.y && x < right && y < low && dx * dx + dy * dy <= r * r + 0.01
    }

    /// The same in rectangles: the round corners become small steps.
    #[cfg(any(not(target_os = "macos"), test))]
    fn steps(&self) -> Vec<Place> {
        const STEP: f64 = 2.;
        let r = self.r.min(self.w / 2.).min(self.h / 2.).max(0.);
        let mut all = vec![Place { x: self.x, y: self.y + r, width: self.w, height: self.h - 2. * r }];
        for i in 0..(r / STEP).ceil() as u32 {
            let from = f64::from(i) * STEP;
            let (tall, away) = (STEP.min(r - from), r - from - STEP / 2.);
            let side = r - (r * r - away * away).max(0.).sqrt();
            all.extend([self.y + from, self.y + self.h - from - tall].map(|y| Place { x: self.x + side, y, width: self.w - 2. * side, height: tall }));
        }
        all
    }
}

pub struct Phone {
    pub id: u32,
    pub twin: u32,
    pub space: String,
    window: Window,
    frame: Drawing,
    /// The developer tools of its page, and whether they can be seen already. They go before the page does.
    pub dev: Option<engine::Tools>,
    pub live: bool,
    pub page: Option<View>,
    profile: &'static str,
    held: Held,
    url: String,
    title: String,
    error: Option<(String, String)>,
    here: bool,
    /// Its tab has yet to open.
    waits: bool,
    /// In step with the tab, and which of the two was used last.
    link: bool,
    leads: bool,
    /// The address both have been brought to, and what was typed for a page that then sent the visitor on.
    met: String,
    typed: Option<String>,
    asks: HashMap<String, String>,
    turn: u32,
    gift: Option<String>,
    /// The browser's bars are shrunk, and the page asked for the whole screen.
    fit: (bool, bool),
    spot: Place,
    /// The screen of the phone, and how round its corners are.
    glass: Place,
    round_by: f64,
    body: Place,
    scale: f64,
    seen: bool,
    /// How wide a page without a tag for phones has to be laid out.
    wide: f64,
    solid: Vec<Shape>,
    mid: (f64, f64),
    size: Size,
    moving: Option<Instant>,
    ready: bool,
    shown: bool,
    pressed: bool,
    clear: Option<bool>,
    floats: Option<bool>,
    /// What goes on once there is a picture of the page, and for which one it waits.
    next: Option<Then>,
    nth: u32,
    frozen: bool,
    /// How the page looked last and when, and since when a picture is on its way.
    last: Option<(Instant, Shot)>,
    flying: Option<Instant>,
    /// The page takes its next shape as soon as there is a picture to hide it. Then: the drawing hides it, and has the picture of what comes.
    shapes: bool,
    hid: bool,
    has: bool,
    round: u32,
    told: String,
    agent: String,
    volume: Option<f64>,
    /// A new window that a click asked for opens in place of the page, because a phone shows one at a time.
    onward: Rc<Cell<bool>>,
    /// What tools have to do with the page in it.
    ai: Mark,
}

const TILE: f64 = 512.;

fn number(v: &Value) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.)
}

fn place_of(v: &Value, w: &str, h: &str) -> Place {
    Place { x: number(&v["x"]), y: number(&v["y"]), width: number(&v[w]), height: number(&v[h]) }
}

fn bulk(d: &Device) -> (f64, f64) {
    let e = edges(d);
    (d.w + e.l + e.r, d.h + e.t + e.b)
}

/// Big enough for the phone both upright and on its side, so that turning it never has to resize the window.
fn measure(h: &Held, zoom: &Value, area: Place, per: Option<f64>) -> Size {
    let (d, other) = (h.model, folded(h.model));
    let pair: Vec<&Device> = std::iter::once(d).chain(other).collect();
    // A phone that folds keeps one size, open or closed.
    let mm = pair.iter().map(|x| bulk(x).0.max(bulk(x).1) / x.per).fold(0., f64::max);
    let fit = pair.iter().map(|x| x.per).fold(f64::MAX, f64::min).min((area.height - BAR - AIR - EDGE) / mm).min((area.width - 2. * EDGE) / mm);
    let k = match (per, zoom.as_f64()) {
        (Some(per), _) if *zoom == "real" => per / d.per,
        (_, Some(n)) => n,
        _ => (fit / d.per).max(0.2),
    };
    let (long, b) = (mm * d.per * k, bulk(d));
    let (w, h) = if h.turned { (b.1 * k, b.0 * k) } else { (b.0 * k, b.1 * k) };
    // A phone that folds has one button more, and Android has Back.
    let more = if other.is_none() {
        0.
    } else if d.os == Os::Android {
        100.
    } else {
        46.
    };
    let bar = (LEAST + more).max(w).round();
    Size {
        k,
        bar,
        seen: (bar.max(w), BAR + AIR + h),
        width: 2. * (long.max(bar) / 2. + PAD).ceil(),
        height: (BAR + AIR + long + PAD).ceil(),
        real: per.is_some(),
    }
}

/// WebKit gives a page whole points only. This finds the smallest size, a few points bigger than its place at most, at which the page counts exactly `w` by `h`.
/// The glass around it covers what is too much.
fn whole(w: f64, h: f64, scale: f64) -> (f64, f64, f64) {
    let least = (w * scale - 1e-6).ceil();
    let at = |wide: f64| {
        let k = wide / w * (1. - 5e-7); // so that rounding never leaves it one point short
        (wide, (h * k).ceil(), k)
    };
    (0..9).map(|n| at(least + f64::from(n))).find(|(_, tall, k)| tall / k < h + 1.).unwrap_or_else(|| at(least))
}

/// One half swings over the other, which the drawing shows without the page. Only an iPhone Duo held on its side turns instead. Must match `unfold` in device.js.
fn swings(was: &Held, now: &Held) -> bool {
    let open = if now.model.note.as_deref() == Some("open") { now } else { was };
    let flat = (open.model.crease.as_deref() == Some("across")) != open.turned;
    folded(was.model).is_some_and(|d| d.id == now.model.id) && !(flat && open.model.duo.is_some())
}

fn keep_in(v: f64, lo: f64, hi: f64) -> f64 {
    if lo > hi { f64::midpoint(lo, hi) } else { v.clamp(lo, hi) }
}

/// A page that a tool can work in.
pub struct Acting<'a> {
    /// The tab it is in, or beside.
    pub tab: u32,
    pub view: Option<&'a View>,
    pub url: &'a str,
    pub title: &'a str,
    pub error: Option<&'a (String, String)>,
    pub space: &'a str,
    pub profile: &'static str,
    pub mark: &'a Mark,
    /// What a tool reads about a phone.
    pub how: String,
}

impl Phone {
    pub fn shut_tools(&mut self) {
        self.dev = None;
        self.live = false;
    }

    pub fn failed(&self) -> bool {
        self.error.is_some()
    }

    /// Which device this is and how it is held, for a tool.
    fn described(&self) -> String {
        let (d, a) = (self.held.model, self.layout());
        let note = d.note.as_ref().map(|n| format!(" ({n})")).unwrap_or_default();
        let way = if self.held.turned { "landscape" } else { "portrait" };
        format!("{}{note}, {}, {way}, page {} x {} at {}x", d.name, self.held.browser.name(), a.page.w, a.page.h, d.dpr)
    }

    fn layout(&self) -> Layout {
        let how = list::View { turned: self.held.turned, folded: self.fit.0, cover: self.fit.1 };
        arrange(self.held.model, self.held.browser, how)
    }

    fn tell(&self, name: &str, data: &Value) {
        if self.ready {
            self.frame.view.script(&format!("hear.event({},{data})", json!(name)));
        }
    }

    /// Tells the script beside the page something.
    fn tell_page(&self, main: Main, what: &str, data: &Value) {
        if let Some(page) = &self.page {
            page.beside(main, &format!("globalThis.hear?.({}, {data})", json!(what)), |_| {});
        }
    }

    fn facts(&self) -> Value {
        let (a, d, who) = (self.layout(), self.held.model, agent(self.held.model, self.held.browser));
        json!({
            "w": a.width, "h": a.height, "short": d.w, "long": d.h, "turned": self.held.turned, "platform": who.platform, "apple": d.os != Os::Android,
            "ratio": d.dpr, "hints": who.hints, "safe": a.safe,
        })
    }

    /// Makes the page believe it is on this device, from its next page on.
    fn dress(&self, main: Main, sockets: Option<&str>, teller: Option<engine::Teller>) {
        let Some(page) = &self.page else { return };
        const TURN: &str = include_str!("phone/turn.js");
        let facts = self.facts().to_string();
        let like = format!("{}({facts});", include_str!("phone/like.js").replacen("TURN", TURN.trim(), 1));
        let beside = include_str!("phone/beside.js")
            .replacen("TURN", TURN.trim(), 1)
            .replacen("GUEST", include_str!("../../../screens/device/guest.cjs"), 1)
            .replacen("FACTS", &facts, 1);
        let (open, near): (Vec<&str>, Vec<&str>) =
            (sockets.into_iter().chain([like.as_str()]).collect(), self.gift.as_deref().into_iter().chain([beside.as_str()]).collect());
        page.dress(main, &Dress { agent: &self.agent, dark: self.held.dark, open: &open, beside: &near, teller });
        self.refit(main);
    }

    /// The parts that change while you scroll.
    fn refit(&self, main: Main) {
        let a = self.layout();
        if let Some(page) = &self.page {
            page.shrinks(if a.folded { a.difference * self.scale } else { 0. });
        }
        self.tell_page(main, "facts", &self.facts());
    }

    /// The page that is already there learns that it is held differently.
    fn retell(&self) {
        if let Some(page) = &self.page {
            page.script(&format!("window[Symbol.for('own.phone')]?.({})", self.facts()));
        }
    }

    fn set_place(&self) {
        let (Some(page), s) = (&self.page, self.spot) else { return };
        if s.width > 0. && s.height > 0. {
            let (wide, tall, k) = whole(s.width, s.height, self.scale);
            page.scale(if self.wide > 0. { wide / self.wide } else { k });
            // WebKit draws a page in tiles 512 points high. Each has to end on a whole pixel, or its edge shows as a thin line across the page.
            page.ratio((self.held.model.dpr / k * TILE).ceil() / TILE);
            page.sit(self.glass, self.round_by, Place { width: wide, height: tall, ..s });
        }
        page.fade(!self.seen);
    }
}

impl App {
    // ---- what you chose last ----
    fn choice(&self) -> Value {
        let mut v = json!({ "model": list::first().id, "browsers": {}, "metals": {}, "zoom": "fit", "keys": true, "action": "silent" });
        for (k, x) in self.store.now.rest.get("device").and_then(Value::as_object).into_iter().flatten() {
            v[k] = x.clone();
        }
        v
    }

    fn choose(&mut self, set: impl FnOnce(&mut Value)) {
        let mut v = self.choice();
        set(&mut v);
        self.store.now.rest.insert("device".into(), v);
        self.keep();
    }

    fn browser_for(&self, d: &'static Device) -> Browser {
        let os = json!(match d.os {
            Os::Ios => "ios",
            Os::Ipados => "ipados",
            Os::Android => "android",
        });
        self.choice()["browsers"][os.as_str().unwrap_or_default()].as_str().map_or(offers(d)[0], |b| suited(d, b))
    }

    pub fn phone_at(&self, id: u32) -> Option<usize> {
        self.phones.iter().position(|p| p.id == id)
    }

    pub fn phone_of(&self, tab: u32) -> Option<usize> {
        self.phones.iter().position(|p| p.twin == tab)
    }

    /// The phone whose window is being used.
    pub fn phone_in_front(&self) -> Option<usize> {
        self.phones.iter().position(|p| p.window.is_front())
    }

    /// The one you use, or the one of the tab you are on.
    fn phone_here(&self) -> Option<usize> {
        self.phone_in_front().or_else(|| self.current().and_then(|i| self.phone_of(self.tabs[i].id)))
    }

    // ---- opening and closing ----
    /// `d` says how it is to be held, as far as that is known.
    fn start_phone(&mut self, tab: usize, d: &Value) {
        let choice = self.choice();
        let model = list::device(d["model"].as_str().or_else(|| choice["model"].as_str()).unwrap_or_default());
        let browser = d["browser"].as_str().map_or_else(|| self.browser_for(model), |b| suited(model, b));
        let held = Held { model, browser, turned: d["turned"] == true, dark: d["dark"].as_bool().unwrap_or_else(|| engine::dark(self.main)) };
        let (main, id) = (self.main, self.next);
        self.next += 1;
        let look = Look { title: &model.name, width: 420., height: 700., least: (0., 0.), buttons: (15., 15.) };
        let window = Window::glass(main, &look, Rc::new(move |what| on_app(|a| a.phone_window(id, what))));
        let script = format!("{}\n{}", screens::script("device"), include_str!("phone/frame.js"));
        let heard = Rc::new(move |text: String, reply: Reply| {
            reply.send("");
            soon(main, move |_| {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    on_app(|a| a.phone_heard(id, v[0].as_str().unwrap_or_default(), &v[1]));
                }
            });
        });
        let frame = Drawing::new(
            main,
            Own { host: "device", script: Cow::Owned(script), files: Rc::new(|path| screens::file("device", path)), beside: None, frame: None, heard },
        );
        frame.view.awake(true);
        window.add(&frame);
        let t = &self.tabs[tab];
        let mut p = Phone {
            id,
            twin: t.id,
            space: t.space.clone(),
            window,
            frame,
            dev: None,
            live: false,
            page: None,
            profile: "web",
            agent: agent(model, held.browser).ua,
            held,
            url: t.url.clone(),
            title: t.title.clone(),
            error: None,
            here: false,
            link: true,
            leads: false,
            met: String::new(),
            typed: None,
            asks: HashMap::new(),
            turn: 0,
            gift: None,
            fit: (false, false),
            spot: Place { x: 0., y: 0., width: 0., height: 0. },
            glass: Place { x: 0., y: 0., width: 0., height: 0. },
            round_by: 0.,
            body: Place { x: 0., y: 0., width: 0., height: 0. },
            scale: 1.,
            seen: false,
            wide: 0.,
            solid: Vec::new(),
            mid: (0., 0.),
            size: Size::default(),
            moving: None,
            ready: false,
            shown: false,
            pressed: false,
            clear: None,
            floats: None,
            next: None,
            nth: 0,
            last: None,
            flying: None,
            shapes: false,
            hid: false,
            has: false,
            waits: t.view.is_none(),
            frozen: false,
            round: 0,
            told: String::new(),
            volume: None,
            onward: Rc::default(),
            ai: Mark::default(),
        };
        p.mid = self.first_spot(&p, &choice);
        self.phones.push(p);
        self.place_phone(self.phones.len() - 1);
        if cfg!(target_os = "macos") && !self.passing && !WATCHING.replace(true) {
            self.let_through((0., 0.));
        }
        self.meet(id, true);
        self.push();
    }

    pub fn shut_phone(&mut self, id: u32) {
        if let Some(i) = self.phone_at(id) {
            self.own_gone(id);
            let gone = self.phones.remove(i);
            if let Some(n) = self.at(gone.twin) {
                self.tabs[n].aim = false;
            }
            self.push();
        }
    }

    /// Beside the app if there is room, otherwise over its right side. After that, wherever you last left it.
    fn first_spot(&self, p: &Phone, choice: &Value) -> (f64, f64) {
        let (b, all) = (self.window.bounds(self.main), engine::displays(self.main));
        let on = |x: f64, y: f64| all.iter().find(|d| x >= d.area.x && x <= d.area.x + d.area.width && y >= d.area.y && y < d.area.y + d.area.height);
        if let (Some(x), Some(y)) = (choice["at"]["x"].as_f64(), choice["at"]["y"].as_f64())
            && on(x, y).is_some()
        {
            return (x, y);
        }
        let Some(a) = on(b.x + b.width / 2., b.y + 60.).or(all.first()).map(|d| d.area) else { return (400., 60.) };
        let w = measure(&p.held, &choice["zoom"], a, None).seen.0;
        if b.x + b.width + w + 24. < a.x + a.width { (b.x + b.width + w / 2. + 12., b.y) } else { ((b.x + b.width).min(a.x + a.width) - w / 2. - 28., b.y) }
    }

    /// `mid` is the middle of the bar's top edge on your screen. It stays where you put it, whatever the phone becomes, unless part of the phone would leave the screen.
    fn place_phone(&mut self, i: usize) {
        let (all, zoom) = (engine::displays(self.main), self.choice()["zoom"].clone());
        let p = &mut self.phones[i];
        let (x, y) = p.mid;
        let away = |d: &engine::Display| {
            let a = d.area;
            (x - x.clamp(a.x, a.x + a.width)).hypot(y + 60. - (y + 60.).clamp(a.y, a.y + a.height))
        };
        let Some(on) = all.iter().min_by(|a, b| away(a).total_cmp(&away(b))) else { return };
        let (a, m) = (on.area, measure(&p.held, &zoom, on.area, on.per));
        let x = keep_in(x, a.x + m.seen.0 / 2. + 6., a.x + a.width - m.seen.0 / 2. - 6.);
        let y = (a.y + 2.).max(y.min(a.y + a.height - m.seen.1 - 4.));
        (p.size, p.mid) = (m, (x, y));
        p.moving = Some(Instant::now());
        let off = if self.passing && std::env::var_os(crate::own_key("NEAR")).is_none() { -ASIDE } else { 0. };
        let to = Place { x: (x - m.width / 2.).round() + off, y: y.round() + off, width: m.width, height: m.height };
        if p.window.bounds(self.main) != to {
            p.window.put(self.main, to, false);
        }
        p.window.place(&p.frame, Place { x: 0., y: 0., width: m.width, height: m.height });
        p.window.lights((((m.width - m.bar) / 2.).round() + 15., 15.));
    }

    fn phone_window(&mut self, id: u32, what: Happened) {
        let Some(i) = self.phone_at(id) else { return };
        match what {
            Happened::Closed => return self.shut_phone(id),
            Happened::Moved if !self.passing => {
                let p = &mut self.phones[i];
                if p.moving.is_some_and(|m| m.elapsed() < Duration::from_millis(150)) {
                    return;
                }
                let b = p.window.bounds(self.main);
                p.mid = (b.x + b.width / 2., b.y);
                let at = json!({ "x": p.mid.0, "y": p.mid.1 });
                self.choose(|v| v["at"] = at);
            }
            Happened::Blurred => {
                if self.phones[i].pressed {
                    self.phones[i].tell("loose", &json!(true));
                }
            }
            Happened::Focused => {
                self.phone_used(id);
                self.push();
            }
            _ => {}
        }
        self.level_soon();
    }

    /// While you are in the app, the phone of the tab you are on floats just above it. In any other app it is an ordinary window again.
    pub fn level_phones(&mut self) {
        let (active, front) = (engine::active(self.main), self.current().map(|i| self.tabs[i].id));
        for p in self.phones.iter_mut().filter(|p| p.shown) {
            let up = active && front == Some(p.twin);
            if p.floats != Some(up) {
                p.floats = Some(up);
                p.window.float(up, &self.window);
            }
        }
    }

    /// The Mac gives a see-through window every click inside its rectangle. This hands the empty parts to whatever is behind them.
    fn let_through(&mut self, was: (f64, f64)) {
        if self.phones.is_empty() {
            return WATCHING.set(false);
        }
        let (x, y) = engine::mouse(self.main);
        for p in self.phones.iter_mut().filter(|p| p.shown) {
            let b = p.window.bounds(self.main);
            let (x, y) = (x - b.x, y - b.y);
            let clear = x >= 0. && y >= 0. && x < b.width && y < b.height && !p.pressed && !p.solid.iter().any(|s| s.hit(x, y));
            if p.clear != Some(clear) {
                p.clear = Some(clear);
                p.window.through(clear);
            }
        }
        // Often while the mouse moves, seldom while it rests.
        let wait = if (x, y) == was { 120 } else { 30 };
        later(Duration::from_millis(wait), move |_| on_app(|a| a.let_through((x, y))));
    }

    // ---- the page in the phone ----
    /// Opens an address in the phone. Another kind of site has other logins, so it gets a new page in the same phone.
    fn load_phone(&mut self, id: u32, url: &str, profile: &'static str, how: &How) {
        let Some(i) = self.phone_at(id) else { return };
        let (main, space) = (self.main, self.phones[i].space.clone());
        if self.phones[i].page.is_none() || self.phones[i].profile != profile {
            self.phones[i].shut_tools();
            let (server, onward) = (!self.is_local(&space), self.phones[i].onward.clone());
            let site = if server { self.site(&space, profile) } else { self.own_site(id, profile) };
            let Some(site) = site else {
                self.phones[i].error = Some((url.into(), if server { "The server is not connected." } else { "The page could not be opened." }.into()));
                return self.push();
            };
            let rule = site.may.clone();
            let rule: engine::May = Rc::new(move |t| {
                let answer = rule(t);
                onward.set(t.window && answer.is_ok());
                if t.window && answer.is_ok() { Err(No::Unasked) } else { answer }
            });
            let said = Rc::new(move |s| on_app(|a| a.phone_said(id, s)));
            let heard = Rc::new(move |text: String| {
                if let Ok(Value::Array(v)) = serde_json::from_str(&text) {
                    on_app(|a| a.phone_page_says(id, &v));
                }
            });
            let page = View::phone(main, &Site { may: rule, ..site }, heard, said);
            page.awake(true);
            let p = &mut self.phones[i];
            p.window.add(&page);
            p.window.add(&p.frame);
            (p.page, p.profile, p.here, p.wide) = (Some(page), profile, false, 0.);
            p.round += 1;
            p.tell("page", &json!(p.round));
            p.set_place();
        }
        self.dress_phone(i);
        if self.is_local(&self.phones[i].space) {
            self.own_sends(id, url, how);
        }
        let p = &mut self.phones[i];
        p.error = None;
        if !p.here {
            url.clone_into(&mut p.url);
        }
        if let Some(page) = &p.page {
            page.load(url);
        }
        self.push();
    }

    fn dress_phone(&self, i: usize) {
        let p = &self.phones[i];
        let sockets = if self.is_local(&p.space) { None } else { Some(gate::SCRIPT) };
        let teller = self.requests.teller(sockets.is_some() || self.own_gate().is_some());
        p.dress(self.main, sockets, teller);
    }

    /// Something was typed for the phone, or a page in it wants to go on.
    fn open_on_phone(&mut self, id: u32, url: &str, how: &How) {
        let Some(i) = self.phone_at(id) else { return };
        self.phones[i].leads = true;
        if how.mine {
            if let Some(port) = port_of(url).filter(|_| is_local(url)) {
                self.grants_of(&self.phones[i].space.clone()).allow(port);
            }
            self.phones[i].typed = Some(url.into());
        }
        self.load_phone(id, url, if is_local(url) { "dev" } else { "web" }, how);
    }

    pub fn phone_said(&mut self, id: u32, what: Said) {
        let Some(i) = self.phone_at(id) else { return };
        let p = &mut self.phones[i];
        match what {
            Said::Changed | Said::Finished => {
                if let Some(page) = p.page.as_ref().filter(|_| p.here) {
                    let (url, title) = (page.address(), page.title());
                    if url.starts_with("http") {
                        p.url = url;
                    }
                    if !title.is_empty() {
                        p.title = title;
                    }
                }
                self.went(id, true);
            }
            Said::Came => {
                (p.here, p.error, p.wide) = (true, None, 0.);
                p.ai.new_page();
                p.url = p.page.as_ref().map(View::address).unwrap_or_default();
                p.title.clear();
                if let Some(typed) = p.typed.take().filter(|t| *t != p.url) {
                    p.asks.insert(p.url.clone(), typed);
                }
                p.fit = (false, false);
                p.set_place();
                p.tell("came", &Value::Null);
                if let Some(v) = p.volume {
                    p.tell_page(self.main, "volume", &json!(v));
                }
                if p.gift.take().is_some() {
                    self.dress_phone(i);
                } else {
                    p.refit(self.main);
                }
                self.went(id, true);
            }
            Said::Failed { address, words, code } => {
                let why =
                    self.servers.get(&p.space).map_or_else(|| self.own.reason(&target(&address)), |s| s.reasons.lock().ok()?.get(&target(&address)).cloned());
                if !address.is_empty() {
                    p.url.clone_from(&address);
                }
                p.error = Some((p.url.clone(), capital(why.unwrap_or_else(|| failure(code, &words)))));
            }
            Said::Crashed => p.error = Some((p.url.clone(), "This page stopped working. Reload to open it again.".into())),
            Said::Closed => return self.shut_phone(id),
            Said::Wants { address, by, .. } if p.onward.replace(false) => return self.open_on_phone(id, &address, &How { by: Some(by), ..How::default() }),
            // The questions stand in the tab, which has room for them.
            what @ (Said::Wants { .. } | Said::File(_)) => {
                let twin = p.twin;
                return self.said(twin, what);
            }
            Said::Menu(at) => return self.phone_page_menu(id, at),
            Said::Told { text, reply } => return self.told(id, &text, reply),
            Said::Log { bad, text } => return p.ai.note(if bad { "error" } else { "warning" }, &text),
            _ => {}
        }
        self.push();
    }

    /// What the script beside the page tells.
    fn phone_page_says(&mut self, id: u32, v: &[Value]) {
        let Some(i) = self.phone_at(id) else { return };
        let (what, data) = (v.first().and_then(Value::as_str).unwrap_or_default(), v.get(1).cloned().unwrap_or_default());
        match what {
            "look" | "field" | "lift" => self.phones[i].tell("guest", &json!([what, data])),
            "wide" => {
                self.phones[i].wide = number(&data);
                self.phones[i].set_place();
            }
            "touched" => {
                self.phone_used(id);
                self.phones[i].tell("focus", &Value::Null);
            }
            _ => {}
        }
    }

    fn phone_page_menu(&mut self, id: u32, at: engine::Touched) {
        let Some(i) = self.phone_at(id) else { return };
        let mut items = Vec::new();
        if at.link.starts_with("http:") || at.link.starts_with("https:") {
            let (open, link, twin) = (at.link.clone(), at.link.clone(), self.phones[i].twin);
            items.extend([
                Item::call("Open link in new tab", "", move || on_app(|a| a.follow(twin, &open))),
                Item::call("Copy link", "", move || on_app(|a| a.copied(&link))),
                Item::line(),
            ]);
        }
        if at.field {
            items.extend([
                Item::role("Cut", engine::Role::Cut),
                Item::role("Copy", engine::Role::Copy),
                Item::role("Paste", engine::Role::Paste),
                Item::line(),
            ]);
        } else if !at.text.trim().is_empty() {
            items.extend([Item::role("Copy", engine::Role::Copy), Item::line()]);
        }
        let back = self.phones[i].page.as_ref().is_some_and(View::can_back);
        items.extend([
            Item::call("Back", "", move || on_app(|a| a.phone_does(id, "back"))).on(back),
            Item::call("Reload", "", move || on_app(|a| a.phone_does(id, "reload"))),
            Item::line(),
            crate::pages::inspect(id, &at),
        ]);
        let at = Cell::new(Some((at, items)));
        soon(self.main, move |main| {
            if let Some((at, items)) = at.take() {
                at.show(main, items);
            }
        });
    }

    // ---- in step ----
    /// This one was used last, so the other follows it.
    pub fn phone_used(&mut self, id: u32) {
        for p in &mut self.phones {
            if p.id == id || p.twin == id {
                p.leads = p.id == id;
            }
        }
    }

    /// The app's own window came to the front, so the tab in it leads now.
    pub fn tab_used(&mut self) {
        if let Some(i) = self.current() {
            self.phone_used(self.tabs[i].id);
        }
        self.level_soon();
        self.push();
    }

    /// The Mac says only a moment later which app and which window are in front now.
    pub fn level_soon(&self) {
        soon(self.main, |_| on_app(Self::level_phones));
    }

    /// The person sent a tab to an address.
    pub fn phone_typed(&mut self, tab: u32, url: &str) {
        self.phone_used(tab);
        if let Some(i) = self.phone_of(tab) {
            self.phones[i].typed = Some(url.into());
        }
    }

    /// A page has a new address. Only the one you used last is followed, or a site that sends phones somewhere else would pull the two back and forth for ever.
    pub fn went(&mut self, id: u32, phone: bool) {
        let Some(i) = (if phone { self.phone_at(id) } else { self.phone_of(id) }) else { return };
        let here = self.tabs.iter().find(|t| t.id == id).map(|t| (t.url.clone(), t.here));
        let p = &mut self.phones[i];
        if !phone
            && !p.leads
            && let Some((url, true)) = &here
            && let Some(typed) = p.typed.take().filter(|t| t != url)
        {
            p.asks.insert(url.clone(), typed);
        }
        if !p.link || p.leads != phone {
            return;
        }
        p.turn += 1;
        let (id, turn) = (p.id, p.turn);
        later(Duration::from_millis(400), move |_| {
            on_app(|a| {
                if a.phone_at(id).is_some_and(|i| a.phones[i].turn == turn) {
                    a.meet(id, false);
                }
            });
        });
    }

    /// Brings the one that follows to where the other is. If a site sent the leader on because of what it is, the other opens what was typed.
    fn meet(&mut self, id: u32, first: bool) {
        let Some(i) = self.phone_at(id) else { return };
        let Some(t) = self.at(self.phones[i].twin).map(|n| &self.tabs[n]) else { return };
        let p = &mut self.phones[i];
        if !p.link && !first {
            return;
        }
        let (from, error, to) = if p.leads {
            (&p.url, &p.error, (&t.url, t.view.is_some() && t.error.is_none()))
        } else {
            (&t.url, &t.error, (&p.url, p.page.is_some() && p.error.is_none()))
        };
        let url = error.as_ref().map(|e| &e.0).or_else(|| p.asks.get(from)).unwrap_or(from).clone();
        if !url.starts_with("http:") && !url.starts_with("https:") {
            return;
        }
        let there = to.1 && (*to.0 == url || (!first && p.met == url));
        p.met.clone_from(&url);
        if there {
            return;
        }
        p.turn += 1;
        let (turn, leader) = (p.turn, if p.leads { p.page.as_ref() } else { t.view.as_ref() });
        match leader {
            Some(view) => {
                let (main, to) = (self.main, url.clone());
                view.beside(main, KEPT, move |kept| {
                    let to = to.clone();
                    soon(main, move |_| on_app(|a| a.hand_over(id, turn, &to, kept)));
                });
                // A page that is busy must not hold the other one up.
                later(Duration::from_millis(1500), move |_| on_app(|a| a.hand_over(id, turn, &url, None)));
            }
            None => soon(self.main, move |_| on_app(|a| a.hand_over(id, turn, &url, None))),
        }
    }

    /// Cookies and saved data are shared as they are. What a site keeps for one tab only, sometimes a login, is handed over like when a tab is duplicated.
    fn hand_over(&mut self, id: u32, turn: u32, url: &str, kept: Option<String>) {
        let Some(i) = self.phone_at(id).filter(|&i| self.phones[i].turn == turn) else { return };
        self.phones[i].turn += 1;
        let origin = Url::parse(url).map(|u| u.origin().ascii_serialization()).unwrap_or_default();
        let list = kept
            .filter(|k| k.len() < 2_000_000)
            .and_then(|k| serde_json::from_str::<(String, String)>(&k).ok())
            .filter(|(o, l)| *o == origin && l != "[]")
            .map(|(_, l)| l);
        let fill = list.filter(|l| serde_json::from_str::<Vec<(String, String)>>(l).is_ok()).map(|l| {
            format!("(() => {{ if (window.top !== window || location.origin !== {}) return; for (const [k, v] of {l}) try {{ if (sessionStorage.getItem(k) === null) sessionStorage.setItem(k, v); }} catch {{}} }})();", json!(origin))
        });
        let profile = if is_local(url) { "dev" } else { "web" };
        if self.phones[i].leads {
            let twin = self.phones[i].twin;
            if let (Some(fill), Some(view)) = (
                fill,
                self.at(twin)
                    .and_then(|n| self.tabs[n].view.as_ref())
                    .filter(|v| Url::parse(&v.address()).is_ok_and(|u| u.origin().ascii_serialization() == origin)),
            ) {
                view.beside(self.main, &fill, |_| {});
            }
            self.open(url, How { tab: Some(twin), ..How::default() });
            self.phone_used(id);
            self.phones[i].typed = None;
        } else {
            self.phones[i].gift = fill;
            self.load_phone(id, url, profile, &How::default());
        }
    }

    // ---- what you can change ----
    /// `d` holds what is new, as the drawing sends it.
    fn change_phone(&mut self, id: u32, d: &Value) {
        self.hold_phone(id, d, true);
    }

    /// `keep` is for what the person chose: the next phone starts with it.
    fn hold_phone(&mut self, id: u32, d: &Value, keep: bool) {
        let Some(i) = self.phone_at(id) else { return };
        let was = self.phones[i].held.clone();
        let mut now = was.clone();
        if let Some(n) = d["model"].as_str().and_then(list::find) {
            if keep {
                self.choose(|v| v["model"] = json!(n.id));
            }
            if n.os != now.model.os {
                now.browser = self.browser_for(n);
            }
            now.browser = suited(n, now.browser.id());
            now.model = n;
        }
        if let Some(b) = d["browser"].as_str().and_then(Browser::from_id).filter(|b| offers(now.model).contains(b)) {
            now.browser = b;
            let os = match now.model.os {
                Os::Ios => "ios",
                Os::Ipados => "ipados",
                Os::Android => "android",
            };
            if keep {
                self.choose(|v| v["browsers"][os] = json!(b.id()));
            }
        }
        now.turned = d["turned"].as_bool().unwrap_or(now.turned);
        now.dark = d["dark"].as_bool().unwrap_or(now.dark);
        let zoom = &d["zoom"];
        if *zoom == "fit" || *zoom == "real" || zoom.as_f64().is_some_and(|z| (0.1..=3.).contains(&z)) {
            self.choose(|v| v["zoom"] = zoom.clone());
        }
        if let Some(keys) = d["keys"].as_bool() {
            self.choose(|v| v["keys"] = json!(keys));
        }
        if let Some(m) = d["metal"].as_str().filter(|m| now.model.metals.iter().any(|x| x == m)) {
            let ids: Vec<&str> = std::iter::once(now.model).chain(folded(now.model)).map(|d| d.id.as_str()).collect();
            self.choose(|v| ids.iter().for_each(|id| v["metals"][*id] = json!(m)));
        }
        if let Some(a) = d["action"].as_str().filter(|a| ACTIONS.iter().any(|x| x.0 == *a)) {
            self.choose(|v| v["action"] = json!(a));
        }
        if now == was {
            self.place_phone(i);
            return self.push();
        }
        let moves = now.turned != was.turned || now.model.id != was.model.id;
        let agent = agent(now.model, now.browser).ua;
        let p = &mut self.phones[i];
        let other = agent != p.agent;
        (p.held, p.agent, p.fit.0) = (now, agent, false);
        let finish = move |a: &mut App| {
            let Some(i) = a.phone_at(id) else { return };
            a.phones[i].frozen = false;
            a.place_phone(i);
            a.dress_phone(i);
            a.phones[i].retell();
            // Sites choose what to send by the browser's name, so a new name needs a new page.
            if other
                && a.phones[i].error.is_none()
                && let Some(page) = &a.phones[i].page
            {
                page.reload(false);
            }
            a.push();
        };
        // While a phone swings open or shut, nothing of the page is seen. It gets its next shape meanwhile.
        let swings = swings(&was, &self.phones[i].held);
        if moves && !swings {
            // The drawing moves with a picture of the page in it, which has to show the page in its next shape. The page takes that behind a picture of how it is now.
            self.phones[i].frozen = true;
            self.wait(id, finish);
            let p = &mut self.phones[i];
            if p.page.is_some() && p.ready {
                (p.hid, p.has) = (false, false);
                let since = |t: Instant, most| t.elapsed() < Duration::from_millis(most);
                let (flies, fresh) = (p.flying.is_some_and(|t| since(t, 400)), p.last.as_ref().is_some_and(|l| since(l.0, 1200)));
                p.tell("hold", &json!(fresh && !flies));
                if flies || !fresh {
                    p.shapes = true;
                    if !flies {
                        self.fresh_still(id);
                    }
                } else {
                    self.reshape(id);
                }
            } else {
                let nth = self.phones[i].nth;
                self.go_on(id, nth);
            }
        } else {
            finish(self);
        }
    }

    fn fold_phone(&mut self, id: u32) {
        let Some(p) = self.phone_at(id).map(|i| &self.phones[i]) else { return };
        if let Some(to) = folded(p.held.model) {
            // Opening an iPhone Duo leaves it on its side.
            let turned = if list::tips(to) { !p.held.turned } else { p.held.turned };
            self.change_phone(id, &json!({ "model": to.id, "turned": turned }));
        }
    }

    /// Takes a picture of the page for the moments in which the page itself cannot follow the drawing, and then goes on.
    fn still(&mut self, id: u32, then: impl FnOnce(&mut Self) + 'static) {
        self.wait(id, then);
        self.fresh_still(id);
    }

    /// Goes on when the drawing has the picture, or after a while without one.
    fn wait(&mut self, id: u32, then: impl FnOnce(&mut Self) + 'static) {
        let Some(i) = self.phone_at(id) else { return };
        if let Some(before) = self.phones[i].next.replace(Box::new(then)) {
            before(self);
        }
        let Some(p) = self.phone_at(id).map(|i| &mut self.phones[i]) else { return };
        p.nth += 1;
        let nth = p.nth;
        later(Duration::from_millis(400), move |_| on_app(|a| a.go_on(id, nth)));
    }

    /// Behind a picture of itself the page takes the shape it has on the phone as that is held now.
    fn reshape(&mut self, id: u32) {
        let (all, zoom) = (engine::displays(self.main), self.choice()["zoom"].clone());
        let Some(i) = self.phone_at(id).filter(|&i| self.phones[i].frozen) else { return };
        let p = &mut self.phones[i];
        let Some(on) = all.iter().find(|d| p.mid.0 >= d.area.x && p.mid.0 < d.area.x + d.area.width).or(all.first()) else { return };
        if let (Some(page), Some((_, shot))) = (&p.page, &p.last) {
            page.cover(self.main, Some(shot));
        }
        let page = p.layout().page;
        (p.spot.width, p.spot.height) = (page.w, page.h);
        p.scale = measure(&p.held, &zoom, on.area, on.per).k;
        p.set_place();
        self.dress_phone(i);
        self.phones[i].retell();
        self.take(id, true);
    }

    fn go_on(&mut self, id: u32, nth: u32) {
        if let Some(then) = self.phone_at(id).filter(|&i| self.phones[i].nth == nth).and_then(|i| self.phones[i].next.take()) {
            then(self);
        }
    }

    fn fresh_still(&mut self, id: u32) {
        self.take(id, false);
    }

    /// `next`: how the page will look on the phone once it has turned.
    fn take(&mut self, id: u32, next: bool) {
        let main = self.main;
        let Some(p) = self.phone_at(id).map(|i| &mut self.phones[i]) else { return };
        let nth = p.nth;
        if !next {
            p.flying = Some(Instant::now());
        }
        let Some(page) = &p.page else { return self.go_on(id, nth) };
        page.shot(main, None, p.spot.width * p.scale * 2., move |shot| {
            soon(main, move |_| {
                on_app(|a| {
                    let Some(i) = a.phone_at(id) else { return };
                    let p = &mut a.phones[i];
                    if !next {
                        p.flying = None;
                        p.last = shot.clone().map(|s| (Instant::now(), s));
                        // It is only of use right after a press, and big.
                        later(Duration::from_millis(1500), move |_| {
                            on_app(|a| {
                                if let Some(i) = a.phone_at(id) {
                                    a.phones[i].last.take_if(|l| l.0.elapsed() > Duration::from_millis(1400));
                                }
                            });
                        });
                    }
                    let shapes = !next && std::mem::take(&mut p.shapes);
                    if let Some(bytes) = shot.and_then(|s| s.jpeg()) {
                        p.tell("still", &json!({ "src": format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)), "nth": nth, "next": next }));
                        if shapes {
                            a.reshape(id);
                        }
                    } else {
                        a.go_on(id, nth);
                    }
                });
            });
        });
    }

    // ---- pictures ----
    fn shoot_phone(&mut self, id: u32, how: &'static str) {
        let Some(i) = self.phone_at(id) else { return };
        self.phones[i].tell("flash", &Value::Null);
        let wait = if how == "body" { 420 } else { 0 };
        later(Duration::from_millis(wait), move |_| {
            with(|a| {
                a.phone_picture(id, how, move |png| {
                    on_app(|a| a.keep_picture(id, png));
                });
            });
        });
    }

    /// `body` is the phone with its page, `page` the page alone, `all` the page from top to bottom.
    pub fn phone_picture(&self, id: u32, how: &'static str, done: impl Fn(Option<Vec<u8>>) + 'static) {
        let main = self.main;
        let Some(p) = self.phone_at(id).map(|i| &self.phones[i]) else { return done(None) };
        let Some(page) = &p.page else { return done(None) };
        let done = Rc::new(done);
        let (w, h, ratio) = (p.spot.width * p.scale, p.spot.height * p.scale, p.held.model.dpr);
        let later_on = move |f: Rc<dyn Fn(Option<Vec<u8>>)>, png| soon(main, move |_| f(png));
        match how {
            "page" => page.shot(main, None, p.spot.width * ratio, move |s| later_on(done.clone(), s.and_then(|s| s.png()))),
            "all" => page.beside(main, "String(document.documentElement.scrollHeight)", move |tall| {
                let (tall, done) = (tall.and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.), done.clone());
                soon(main, move |_| {
                    on_app(|a| {
                        let Some(p) = a.phone_at(id).map(|i| &a.phones[i]) else { return };
                        let zoom = if p.wide > 0. { p.scale * p.spot.width / p.wide } else { p.scale };
                        let part = Place { x: 0., y: 0., width: w, height: (tall * zoom).max(h).min((16000. / ratio).floor() * p.scale) };
                        if let Some(page) = &p.page {
                            page.shot(main, Some(part), p.spot.width * ratio, move |s| later_on(done.clone(), s.and_then(|s| s.png())));
                        }
                    });
                });
            }),
            _ => {
                const AROUND: f64 = 24.;
                let (b, size) = (p.body, p.size);
                let x = (b.x - AROUND).floor().max(0.);
                let y = (b.y - AROUND).floor().max(45.);
                let area = Place {
                    x,
                    y,
                    width: ((b.x + b.width + AROUND).ceil() - x).min(size.width - x),
                    height: ((b.y + b.height + AROUND).ceil() - y).min(size.height - y),
                };
                let (seen, spot) = (p.seen, Place { x: p.spot.x - x, y: p.spot.y - y, width: w, height: h });
                page.shot(main, None, w * 2., move |inner| {
                    let done = done.clone();
                    soon(main, move |_| {
                        on_app(|a| {
                            let Some(p) = a.phone_at(id).map(|i| &a.phones[i]) else { return };
                            p.frame.view.shot(main, None, size.width * 2., move |outer| {
                                let mut layers: Vec<(Shot, Place)> = inner.clone().filter(|_| seen).map(|s| (s, spot)).into_iter().collect();
                                layers.extend(outer.map(|s| (s, Place { x: -x, y: -y, width: size.width, height: size.height })));
                                later_on(done.clone(), Shot::stack(&layers, area.width, area.height, 2.));
                            });
                        });
                    });
                });
            }
        }
    }

    fn keep_picture(&mut self, id: u32, png: Option<Vec<u8>>) {
        let Some((i, png)) = self.phone_at(id).zip(png) else { return self.toast("The picture could not be taken.", None) };
        let folder = if self.passing { self.folder.clone() } else { std::env::home_dir().unwrap_or_default().join("Downloads") };
        let name = format!("{} {}", self.phones[i].held.model.name, engine::stamp());
        let file = (1..).map(|n| folder.join(if n == 1 { format!("{name}.png") } else { format!("{name} {n}.png") })).find(|f| !f.exists());
        match file.filter(|f| std::fs::write(f, png).is_ok()) {
            Some(f) => self.toast("Picture saved in Downloads", Some(json!({ "label": "Show", "act": "reveal", "data": f.to_string_lossy() }))),
            None => self.toast("The picture could not be taken.", None),
        }
    }

    // ---- messages from the drawing ----
    fn phone_heard(&mut self, id: u32, what: &str, d: &Value) {
        let Some(i) = self.phone_at(id) else { return };
        let main = self.main;
        let p = &mut self.phones[i];
        match what {
            "ready" => {
                (p.ready, p.told) = (true, String::new());
                if p.page.is_some() {
                    p.tell("page", &json!(p.round));
                }
                self.push();
            }
            "set" => self.change_phone(id, d),
            "fit" => {
                let now = (d["folded"] == true, d["cover"] == true);
                if now != p.fit {
                    p.fit = now;
                    p.refit(main);
                }
            }
            "place" => p.body = place_of(&d["body"], "width", "height"),
            // While the page takes its next shape, its old place no longer counts.
            "hole" if p.frozen => {}
            "hole" => {
                let (spot, seen) = (place_of(d, "w", "h"), d["seen"] == true);
                let other = (spot.width, spot.height) != (p.spot.width, p.spot.height);
                (p.glass, p.round_by) = (place_of(&d["glass"], "w", "h"), number(&d["glass"]["r"]));
                (p.spot, p.seen, p.scale) = (spot, seen, d["k"].as_f64().filter(|k| *k > 0.).unwrap_or(1.));
                let part = |v: &Value| Some(Place { x: v[0].as_f64()?, y: v[1].as_f64()?, width: v[2].as_f64()?, height: v[3].as_f64()? });
                let covers = d["covers"].as_array().into_iter().flatten().filter_map(part).collect();
                p.frame.open(seen.then_some(Place { width: spot.width * p.scale, height: spot.height * p.scale, ..spot }), covers);
                p.set_place();
                if let Some(page) = &p.page {
                    page.cover(main, None);
                }
                if seen {
                    p.tell("shown", &Value::Null);
                }
                if other && !seen {
                    // The page has its new size already, so the picture can show that instead of the old one.
                    later(Duration::from_millis(60), move |_| on_app(|a| a.fresh_still(id)));
                }
            }
            "picture" => self.fresh_still(id),
            "covered" => {
                (p.hid, p.seen) = (true, false);
                if let Some(page) = &p.page {
                    page.fade(true);
                    page.cover(main, None);
                }
                if p.has {
                    let nth = p.nth;
                    self.go_on(id, nth);
                }
            }
            "pictured" => {
                p.has = true;
                if let Some(nth) = d.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|_| p.hid || !p.frozen) {
                    self.go_on(id, nth);
                }
            }
            "guest" => p.tell_page(main, d[0].as_str().unwrap_or_default(), &d[1]),
            "front" => {
                p.frame.types(*d != "page");
                match &p.page {
                    Some(page) if *d == "page" => p.window.focus(page),
                    _ => p.window.focus(&p.frame),
                }
            }
            "solid" => {
                p.solid = d
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(24)
                    .map(|s| Shape { x: number(&s["x"]), y: number(&s["y"]), w: number(&s["w"]), h: number(&s["h"]), r: number(&s["r"]) })
                    .collect();
                // The Mac is told while the mouse moves, see `let_through`.
                #[cfg(not(target_os = "macos"))]
                p.window.reach(Some(p.solid.iter().flat_map(Shape::steps).collect()));
            }
            "held" => p.pressed = *d == true,
            "drag" => p.window.drag(main),
            "drawn" => self.show_phone(i),
            "shot" => self.pop(vec![
                Item::call("Device and page", "", move || on_app(|a| a.shoot_phone(id, "body"))),
                Item::call("Page only, full resolution", "", move || on_app(|a| a.shoot_phone(id, "page"))),
                Item::call("Whole page, top to bottom", "", move || on_app(|a| a.shoot_phone(id, "all"))),
            ]),
            "more" => self.pop(self.phone_menu(id)),
            "key" => {
                if let (Some(page), Some(k)) = (&p.page, d.as_str().filter(|k| matches!(*k, "Enter" | "Backspace") || k.chars().count() == 1)) {
                    p.window.focus(page);
                    page.letter(k);
                }
            }
            "volume" => {
                if let Some(v) = d.as_f64().map(|v| v.clamp(0., 1.)) {
                    p.volume = Some(v);
                    if let Some(page) = &p.page {
                        page.mute(v == 0.);
                    }
                    p.tell_page(main, "volume", &json!(v));
                }
            }
            "asleep" => {
                if let Some(page) = &p.page {
                    page.hide(*d == true);
                }
            }
            "action" => {
                let now = self.choice()["action"].clone();
                let items = ACTIONS.iter().map(|&(a, label)| {
                    Item::call(&format!("Hold for {}", label.to_lowercase()), "", move || on_app(|x| x.change_phone(id, &json!({ "action": a }))))
                        .ticked(now == a)
                });
                self.pop(items.collect());
            }
            "act" => {
                let (dark, turned) = (p.held.dark, p.held.turned);
                match self.choice()["action"].as_str() {
                    Some("dark") => self.change_phone(id, &json!({ "dark": !dark })),
                    Some("shot") => self.shoot_phone(id, "body"),
                    Some("turn") => self.change_phone(id, &json!({ "turned": !turned })),
                    Some("reload") => self.phone_does(id, "reload"),
                    _ => {}
                }
            }
            "go" => {
                let text: String = d.as_str().unwrap_or_default().chars().take(4000).collect();
                if let Some(url) = to_url(&text, &self.store.now.engine).filter(|_| !text.trim().is_empty()) {
                    self.open_on_phone(id, &url, &How { mine: true, ..How::default() });
                }
            }
            "do" if *d == "blur" => p.tell_page(main, "blur", &Value::Null),
            "do" => self.phone_does(id, d.as_str().unwrap_or_default()),
            "trouble" => eprintln!("The phone reports: {d}"),
            _ => {}
        }
    }

    fn show_phone(&mut self, i: usize) {
        let p = &mut self.phones[i];
        if !std::mem::replace(&mut p.shown, true) {
            if self.passing { p.window.show_aside() } else { p.window.appear() }
        }
        self.place_phone(i);
        self.level_phones();
    }

    pub fn phone_does(&mut self, id: u32, what: &str) {
        let Some(i) = self.phone_at(id) else { return };
        match what {
            "back" | "forward" => {
                self.phone_used(id);
                if let Some(page) = &self.phones[i].page {
                    if what == "back" { page.back() } else { page.forward() }
                }
            }
            "reload" => {
                self.phone_used(id);
                let twin = self.phones[i].twin;
                self.reload_phone(i);
                if let Some(n) = self.at(twin).filter(|_| self.phones[i].link) {
                    match (&self.tabs[n].error, &self.tabs[n].view) {
                        (Some((url, _)), _) => {
                            let url = url.clone();
                            self.open(&url, How { tab: Some(twin), ..How::default() });
                            self.phone_used(id);
                        }
                        (None, Some(view)) => view.reload(false),
                        _ => {}
                    }
                }
            }
            "copy" => self.copied(&self.phones[i].url.clone()),
            "closed" | "leave" => self.shut_phone(id),
            "link" => {
                let on = !self.phones[i].link;
                self.phones[i].link = on;
                if on {
                    self.meet(id, true);
                }
                self.push();
            }
            "fold" => self.fold_phone(id),
            _ => {}
        }
    }

    fn reload_phone(&mut self, i: usize) {
        let p = &self.phones[i];
        match (&p.error, &p.page) {
            (Some((url, _)), _) => {
                let (id, url) = (p.id, url.clone());
                self.load_phone(id, &url, if is_local(&url) { "dev" } else { "web" }, &How::default());
            }
            (None, Some(page)) => page.reload(false),
            _ => {}
        }
    }

    /// The tab was loaded again, so a phone in step with it is too.
    pub fn reload_twin(&mut self, tab: u32) {
        if let Some(i) = self.phone_of(tab).filter(|&i| self.phones[i].link) {
            self.reload_phone(i);
        }
    }

    /// Presses a button of the phone from a menu, as if you had done it there.
    fn press_phone(&mut self, id: u32, role: &'static str) {
        self.still(id, move |a| {
            if let Some(i) = a.phone_at(id) {
                a.phones[i].tell("press", &json!(role));
            }
        });
    }

    /// Its developer tools, in the app's own window.
    pub fn tools_for_phone(&mut self, id: u32) {
        self.aim(id);
        self.chosen("pane", &json!({ "name": "dev", "stay": true }));
    }

    /// Everything you can do to a phone.
    fn phone_menu(&self, id: u32) -> Vec<Item> {
        let Some(p) = self.phone_at(id).map(|i| &self.phones[i]) else { return Vec::new() };
        let (d, now, zoom) = (p.held.model, self.choice(), self.choice()["zoom"].clone());
        let set = |label: &str, v: Value| Item::call(label, "", move || on_app(|a| a.change_phone(id, &v)));
        let press = |label: &str, role: &'static str| Item::call(label, "", move || on_app(|a| a.press_phone(id, role)));
        let does = |label: &str, what: &'static str| Item::call(label, "", move || on_app(|a| a.phone_does(id, what)));
        let has = |r: &str| d.keys.iter().any(|Button(_, _, _, role)| role == r);
        let browsers = BROWSERS.iter().map(|b| set(b.name(), json!({ "browser": b.id() })).ticked(p.held.browser == *b).on(offers(d).contains(b))).collect();
        let sizes = [
            (json!("fit"), "Fit the screen"),
            (json!("real"), "Real size"),
            (json!(0.5), "50%"),
            (json!(0.75), "75%"),
            (json!(1), "100%"),
            (json!(1.25), "125%"),
        ];
        let sizes = sizes.into_iter().map(|(v, label)| {
            let on = v == zoom || v.as_f64().is_some_and(|v| Some(v) == zoom.as_f64());
            set(label, json!({ "zoom": v })).ticked(on)
        });
        let mut items = vec![
            Item::open("Browser", browsers),
            Item::open("Size", sizes.collect()),
            set("Dark mode", json!({ "dark": !p.held.dark })).ticked(p.held.dark),
            set("On-screen keyboard", json!({ "keys": now["keys"] != true })).ticked(now["keys"] == true),
            does("In step with the tab", "link").ticked(p.link),
            Item::line(),
            press("Home", "home"),
            press("Lock or wake", "power"),
            press("Volume up", "up"),
            press("Volume down", "down"),
        ];
        if has("action") {
            let label = ACTIONS.iter().find(|a| now["action"] == a.0).map_or("silent mode".into(), |a| a.1.to_lowercase());
            items.push(press(&format!("Action button: {label}"), "action!"));
        }
        if has("silent") {
            items.push(press("Ring or silent", "silent"));
        }
        if has("camera") {
            items.push(press("Camera", "camera"));
        }
        items.push(set("Rotate", json!({ "turned": !p.held.turned })));
        if folded(d).is_some() {
            items.push(does(if d.note.as_deref() == Some("open") { "Fold" } else { "Unfold" }, "fold"));
        }
        items.extend([
            Item::line(),
            Item::call("Save a picture", "", move || on_app(|a| a.shoot_phone(id, "body"))),
            Item::call("Select UI on the phone", "", move || on_app(|a| a.start_pick(Some(id)))),
            Item::call("Developer tools for the phone", "", move || on_app(|a| a.tools_for_phone(id))),
            Item::line(),
            does("Close the phone", "closed"),
        ]);
        items
    }

    // ---- what the drawing shows ----
    pub fn draw_phones(&mut self) {
        let gone: Vec<u32> = self
            .phones
            .iter()
            .filter(|p| self.at(p.twin).is_none_or(|i| !p.waits && self.tabs[i].view.is_none() && self.tabs[i].error.is_none()))
            .map(|p| p.id)
            .collect();
        gone.into_iter().for_each(|id| self.shut_phone(id));
        for p in self.phones.iter_mut().filter(|p| p.waits) {
            p.waits = !self.tabs.iter().any(|t| t.id == p.twin && t.view.is_some());
        }
        if self.phones.is_empty() {
            return;
        }
        self.level_phones();
        let choice = self.choice();
        let looks: Vec<(f64, f64, String)> = self.phones.iter().map(|p| self.look_of(&p.space)).collect();
        for (p, look) in self.phones.iter_mut().zip(looks) {
            if p.frozen || !p.ready {
                continue;
            }
            let (d, z, page) = (p.held.model, p.size, p.page.as_ref());
            let metal = choice["metals"][&d.id].as_str().filter(|m| d.metals.iter().any(|x| x == m)).unwrap_or(&d.metals[0]);
            let action = choice["action"].as_str().unwrap_or("silent");
            let now = json!({
                "model": d.id, "browser": p.held.browser.id(), "turned": p.held.turned, "dark": p.held.dark, "metal": metal, "zoom": choice["zoom"], "k": z.k, "bar": z.bar, "wide": z.width,
                "keys": choice["keys"], "action": action, "actionName": ACTIONS.iter().find(|a| a.0 == action).map(|a| a.1), "real": z.real, "link": p.link, "folds": folded(d).is_some(),
                "hue": look.0, "tone": look.1, "url": p.url, "title": p.title, "loading": page.is_some_and(View::loading), "back": page.is_some_and(View::can_back),
                "forward": page.is_some_and(View::can_forward), "error": p.error.as_ref().map(|e| &e.1),
            });
            let stamp = now.to_string();
            if stamp != p.told {
                p.tell("device", &now);
                p.told = stamp;
            }
        }
    }

    /// The name of the device that shows this tab, for the button beside the address.
    pub fn phone_name(&self, tab: u32) -> &str {
        self.phone_of(tab).map_or("", |i| &self.phones[i].held.model.name)
    }

    /// Gives the phone's window the keyboard, or the app's own window.
    pub fn bring(&self, id: Option<u32>) {
        if !self.passing {
            id.and_then(|id| self.phone_at(id)).map_or(&self.window, |i| &self.phones[i].window).show();
        }
    }

    /// Where the phone stands, seen from the app's own window.
    pub fn beside(&self, i: usize) -> Place {
        let (p, own) = (&self.phones[i], self.window.bounds(self.main));
        let at = p.window.bounds(self.main);
        Place { x: at.x + p.body.x - own.x, y: at.y + p.body.y - own.y, ..p.body }
    }

    /// The place of the page on the phone, for what is drawn over it.
    pub fn page_on(&self, i: usize) -> Place {
        self.phones[i].spot
    }

    // ---- for tools ----
    /// The page with this number, in a tab or on a phone.
    pub fn acting(&self, id: u32) -> Option<Acting<'_>> {
        if let Some(t) = self.at(id).map(|i| &self.tabs[i]) {
            let phone = self.phone_of(id).map(|i| format!(", also open in a phone window ({}) that keeps the same address", self.phones[i].described()));
            let how = phone.unwrap_or_default();
            return Some(Acting {
                tab: id,
                view: t.view.as_ref(),
                url: &t.url,
                title: &t.title,
                error: t.error.as_ref(),
                space: &t.space,
                profile: t.profile,
                mark: &t.ai,
                how,
            });
        }
        let p = &self.phones[self.phone_at(id)?];
        let how = format!(", shown on {}", p.described());
        Some(Acting {
            tab: p.twin,
            view: p.page.as_ref(),
            url: &p.url,
            title: &p.title,
            error: p.error.as_ref(),
            space: &p.space,
            profile: p.profile,
            mark: &p.ai,
            how,
        })
    }

    pub fn mark(&mut self, id: u32) -> Option<&mut Mark> {
        match self.at(id) {
            Some(i) => Some(&mut self.tabs[i].ai),
            None => self.phone_at(id).map(|i| &mut self.phones[i].ai),
        }
    }

    /// Opens the phone beside a tab for a tool, or holds the one that is there as the tool wants it. What you chose for yourself stays as it is.
    pub fn phone_for_tool(&mut self, tab: u32, d: &Value) -> Option<u32> {
        if let Some(i) = self.phone_of(tab) {
            let id = self.phones[i].id;
            self.hold_phone(id, d, false);
            return Some(id);
        }
        self.start_phone(self.at(tab)?, d);
        self.phone_of(tab).map(|i| self.phones[i].id)
    }

    /// Opens an address on the phone, or its page once more.
    pub fn tool_on_phone(&mut self, id: u32, url: &str, mine: bool) {
        self.open_on_phone(id, url, &How { mine, ..How::default() });
    }

    /// Another size for the phone you use. Without a direction it fits the screen again.
    pub fn zoom_phone(&mut self, i: usize, by: Option<f64>) {
        let (id, at) = (self.phones[i].id, self.phones[i].size.k);
        let to = match by {
            None => Some(json!("fit")),
            Some(f) if f > 1. => STEPS.iter().find(|s| **s > at + 0.01).map(|s| json!(s)),
            Some(_) => STEPS.iter().rfind(|s| **s < at - 0.01).map(|s| json!(s)),
        };
        if let Some(zoom) = to {
            self.change_phone(id, &json!({ "zoom": zoom }));
        }
    }

    pub fn act_on_phone(&mut self, kind: &str, d: &Value) -> Option<Result<crate::app::Answer, String>> {
        let here = self.phone_here().map(|i| self.phones[i].id);
        match (kind, here) {
            ("device", _) => {
                if let Some(id) = self
                    .phone_in_front()
                    .map(|i| self.phones[i].id)
                    .or_else(|| self.phone_of(self.current().map(|i| self.tabs[i].id)?).map(|i| self.phones[i].id))
                {
                    self.shut_phone(id);
                } else if let Some(i) = self.current().filter(|&i| !self.tabs[i].url.is_empty()) {
                    let (id, url) = (self.tabs[i].id, self.tabs[i].url.clone());
                    if self.tabs[i].view.is_none() && self.tabs[i].error.is_none() {
                        self.open(&url, How { tab: Some(id), ..How::default() });
                    }
                    if let Some(i) = self.at(id) {
                        self.start_phone(i, &Value::Null);
                    }
                } else {
                    self.toast("Open a page first, then see it on a phone or tablet.", None);
                }
            }
            ("rotate", Some(id)) => {
                let turned = self.phone_at(id).is_some_and(|i| self.phones[i].held.turned);
                self.change_phone(id, &json!({ "turned": !turned }));
            }
            ("rotate", None) => {}
            // What you use is what the keys and the menu bar mean.
            ("back" | "forward" | "reload", _) if self.phone_in_front().is_some() => {
                let id = self.phones[self.phone_in_front()?].id;
                self.phone_does(id, kind);
            }
            ("reload", _) => {
                if let Some(i) = self.current() {
                    self.reload_twin(self.tabs[i].id);
                }
                return None;
            }
            ("phoneButton", Some(id)) => {
                let role = ["home", "power", "up", "down"].into_iter().find(|r| *d == *r)?;
                self.press_phone(id, role);
            }
            ("phoneButton", None) => self.toast("Open a phone window first.", None),
            ("phoneMenu", Some(id)) => self.pop(self.phone_menu(id)),
            ("phoneMenu", None) => return self.act_on_phone("device", d),
            // For tests: the drawing says something, as if it had been clicked.
            ("phoneSays", Some(id)) if self.passing => self.phone_heard(id, d[0].as_str().unwrap_or_default(), &d[1]),
            _ => return None,
        }
        Some(Ok(None))
    }

    #[cfg(debug_assertions)]
    pub fn phone_page(&self) -> Option<&View> {
        self.phones[self.phone_here()?].page.as_ref()
    }

    /// Asks the drawing or the page of the phone something, for tests.
    pub fn ask_phone(&self, page: bool, script: &str) {
        let what: String = script.chars().take(60).collect();
        if let Some(p) = self.phone_here().map(|i| &self.phones[i]) {
            let view = if page { p.page.as_ref() } else { Some(&p.frame.view) };
            if let Some(view) = view {
                view.ask(script, move |r| println!("phone {}: {what} -> {}", if page { "page" } else { "frame" }, r.unwrap_or_else(|e| e)));
            }
        }
    }

    /// Clicks the red button of every phone, for tests.
    #[cfg(debug_assertions)]
    pub fn press_red(&self) {
        self.phones.iter().for_each(|p| p.window.press_close());
    }

    /// Moves a finger over the phone, for tests.
    #[cfg(debug_assertions)]
    pub fn touch_phone(&self, path: &[Value], frame: bool) {
        if let Some(id) = self.phone_here().map(|i| self.phones[i].id) {
            let (mut wait, last) = (0, path.len().saturating_sub(1));
            for (n, at) in path.iter().enumerate() {
                let (x, y) = (number(&at[0]), number(&at[1]));
                wait += at[2].as_u64().unwrap_or(0);
                let mut kinds = vec![if n == 0 { 0 } else { 1 }];
                if n == last {
                    kinds.push(2);
                }
                later(Duration::from_millis(wait), move |_| {
                    on_app(|a| {
                        if let Some(p) = a.phone_at(id).map(|i| &a.phones[i]) {
                            let (x, y) = if frame { (x, y) } else { (p.spot.x + x * p.scale, p.spot.y + y * p.scale) };
                            kinds.iter().for_each(|k| p.window.finger(x, y, *k));
                        }
                    });
                });
            }
        }
    }

    /// Saves a picture of the phone, for tests.
    pub fn pick_on_phone(&mut self, tools: bool) {
        if let Some(id) = self.phone_here().map(|i| self.phones[i].id) {
            if tools { self.tools_for_phone(id) } else { self.start_pick(Some(id)) }
        }
    }

    /// The mouse over the phone's page, in the page's own pixels.
    pub fn mouse_on_phone(&self, x: f64, y: f64, press: bool) {
        if let Some(p) = self.phone_here().map(|i| &self.phones[i]) {
            p.window.mouse(p.spot.x + x * p.scale, p.spot.y + y * p.scale, press);
        }
    }

    pub fn picture_phone(&self, how: &'static str, to: String) {
        if let Some(id) = self.phone_here().map(|i| self.phones[i].id) {
            self.phone_picture(id, how, move |png| println!("{to}: {:?}", png.map(|p| std::fs::write(&to, &p).map(|()| p.len()))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_phone_itself_takes_clicks() {
        let s = Shape { x: 10., y: 10., w: 100., h: 200., r: 30. };
        assert!(s.hit(60., 100.) && s.hit(11., 100.) && s.hit(60., 11.));
        assert!(!s.hit(11., 11.) && !s.hit(5., 100.) && !s.hit(110., 100.));
        // The steps say the same, except for a pixel or two at the round corners.
        let on = |x: f64, y: f64| s.steps().iter().any(|p| x >= p.x && y >= p.y && x < p.x + p.width && y < p.y + p.height);
        let wrong = (0..240).flat_map(|y| (0..130).map(move |x| (f64::from(x), f64::from(y)))).filter(|&(x, y)| on(x, y) != s.hit(x, y)).count();
        assert!(wrong < 120, "{wrong}");
    }

    #[test]
    fn a_page_counts_exactly_what_the_device_has() {
        let mut off = Vec::new();
        for d in list::devices() {
            for scale in [0.5, 0.67, 0.75, 0.83, 0.9476, 1., 1.25] {
                for turned in [false, true] {
                    let page = arrange(d, offers(d)[0], list::View { turned, ..Default::default() }).page;
                    let (wide, tall, k) = whole(page.w, page.h, scale);
                    assert_eq!((wide / k) as u32, page.w as u32, "{} at {scale}", d.id);
                    assert!(wide <= page.w * scale + 9. && tall <= page.h * scale + 20., "{} at {scale}", d.id);
                    if (tall / k) as u32 != page.h as u32 {
                        off.push((d.id.as_str(), turned, scale, tall / k - page.h));
                    }
                }
            }
        }
        // At a few small sizes no whole number fits, and the page is one point too tall.
        assert!(off.len() <= 1, "{off:?}");
    }

    #[test]
    fn a_folding_phone_keeps_its_size() {
        let area = Place { x: 0., y: 30., width: 1728., height: 1000. };
        for d in list::devices() {
            let held = |model| Held { model, browser: offers(model)[0], turned: false, dark: false };
            let one = measure(&held(d), &json!("fit"), area, None);
            assert!(one.seen.1 <= area.height + 1. && one.width >= one.seen.0, "{} is too big: {:?}", d.id, one.seen);
            if let Some(other) = folded(d) {
                let two = measure(&held(other), &json!("fit"), area, None);
                assert!((one.k * d.per - two.k * other.per).abs() < 1e-9, "{}", d.id);
            }
        }
        assert_eq!(list::devices().count(), 39);
    }

    #[test]
    fn real_size_needs_a_screen_that_knows_its_own() {
        let (area, d) = (Place { x: 0., y: 0., width: 3000., height: 2000. }, list::first());
        let held = Held { model: d, browser: offers(d)[0], turned: false, dark: false };
        assert!((measure(&held, &json!("real"), area, Some(5.)).k - 5. / d.per).abs() < 1e-9);
        assert!(!measure(&held, &json!("real"), area, None).real);
    }
}
