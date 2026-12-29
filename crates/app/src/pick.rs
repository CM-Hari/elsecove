//! Select UI: point at part of a page, try a change on it, and leave a comment for your AI tool.
//! A clear pane over the page does the pointing, so nothing is added to the page and the page does not notice. The comment is written in the app's window, where no page can reach it.
use crate::{
    ai::{one_line, place},
    app::{Answer, App, How, on_app},
    history::cut,
    notes::state_of,
    reach::{on, picture, script},
    server::WORK,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use engine::{Glass, Part, Place, Question, Touch, soon};
use serde_json::{Map, Value, json};
use std::{
    pin::Pin,
    rc::Rc,
    sync::OnceLock,
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, timeout},
};
use tools::{
    address::{is_local, port_of, pretty},
    redact::{clean_url, redact, tidy},
    sourcemap::{map_url, original, plain_file},
};
use url::Url;

const OWN: &str = include_str!("pick/own.js");
const READ: &str = include_str!("pick/element.js");
const WAIT: Duration = Duration::from_secs(4);
const GONE: &str = "That part is no longer on the page.";

/// What is going on, in the page in front or on a phone.
#[derive(Default)]
pub struct Pick {
    tab: Option<u32>,
    editing: bool,
    /// It says "pick something" only once a click can no longer reach the page.
    ready: bool,
    /// Counts the elements and the ends, so that an answer that comes too late is not used.
    turn: u32,
    held: Option<Held>,
    glass: Option<Glass>,
    /// Where the mouse is, and whether the page is being asked what is there.
    spot: Option<(f64, f64)>,
    asking: bool,
}

/// The element you picked, and what you tried on it.
struct Held {
    info: Value,
    picture: Option<Vec<u8>>,
    set: Map<String, Value>,
    words: Option<String>,
    /// Tells when it is known where the element was made.
    traced: watch::Receiver<bool>,
}

// ---- one thing at a time, in the order you did them ----
// Saving waits for the change made just before it, and cancelling for the element to be read.
type Job = Pin<Box<dyn Future<Output = ()> + Send>>;

fn in_turn(job: impl Future<Output = Result<(), String>> + Send + 'static) {
    static QUEUE: OnceLock<mpsc::UnboundedSender<Job>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (add, mut jobs) = mpsc::unbounded_channel::<Job>();
        WORK.spawn(async move {
            while let Some(job) = jobs.recv().await {
                job.await;
            }
        });
        add
    });
    let _ = queue.send(Box::pin(async move {
        if let Err(why) = job.await {
            let _ = on(move |a| a.toast(&why, None)).await;
        }
    }));
}

async fn own(id: u32, what: String) -> Result<Value, String> {
    script(id, true, format!("{OWN}\nreturn JSON.stringify((__pick.{what}) ?? null);"), WAIT).await
}

/// The tab, if the step is still this one.
async fn at_step(editing: bool) -> Result<Option<u32>, String> {
    on(move |a| a.pick.tab.filter(|_| a.pick.editing == editing)).await
}

// ---- starting and stopping ----
async fn start(id: Option<u32>) -> Result<(), String> {
    stop().await?;
    let began = on(move |a| {
        let Some(view) = id.and_then(|id| a.acting(id)).filter(|t| t.error.is_none()).and_then(|t| t.view) else { return false };
        let main = a.main;
        let glass = Glass::over(main, view, Rc::new(move |t| soon(main, move |_| on_app(|a| a.touch(t)))));
        a.pick = Pick { tab: id, ready: true, turn: a.pick.turn + 1, glass: Some(glass), ..Pick::default() };
        a.point();
        a.push();
        true
    });
    if began.await? { Ok(()) } else { Err("Open a page first, then select something on it.".into()) }
}

async fn stop() -> Result<(), String> {
    on(|a| {
        let was = std::mem::take(&mut a.pick);
        a.pick.turn = was.turn + 1;
        let Some(id) = was.tab else { return };
        // Nobody waits for this: a page behind another one, or a busy one, can take long to answer.
        if let Some(view) = a.acting(id).and_then(|t| t.view) {
            view.run(true, &format!("{OWN}\n__pick.undo(); __pick.drop(); return '';"), |_| {});
        }
        if was.editing {
            a.lower();
            a.tell("unpick", &Value::Null);
        }
        drop(was);
        if a.phone_at(id).is_some() {
            a.bring(Some(id));
        } else {
            a.focus();
        }
        a.push();
    })
    .await
}

async fn again() -> Result<(), String> {
    on(|a| {
        a.lower();
        a.pick.turn += 1;
        (a.pick.editing, a.pick.held, a.pick.asking) = (false, None, false);
        a.point();
        a.push();
    })
    .await
}

// ---- the element ----
async fn choose(x: f64, y: f64) -> Result<(), String> {
    let Some(id) = at_step(false).await? else { return Ok(()) };
    on(|a| {
        a.pick.editing = true;
        a.push();
    })
    .await?;
    let done = async {
        let taken = own(id, format!("take({x}, {y})")).await?;
        hold(id, taken).await
    };
    if let Err(why) = done.await {
        again().await?;
        return Err(why);
    }
    Ok(())
}

/// From the element to what is around it, and back down again.
async fn go(way: &'static str) -> Result<(), String> {
    let Some(id) = at_step(true).await? else { return Ok(()) };
    undo(id).await;
    let to = own(id, format!("move('{way}')")).await?;
    if to.is_null() { Ok(()) } else { hold(id, to).await }
}

async fn hold(id: u32, taken: Value) -> Result<(), String> {
    const NO: &str = "That part of the page cannot be selected.";
    if !taken["way"].is_array() {
        return Err(NO.into());
    }
    // The names of its components can only be read among the page's own scripts. Whatever comes back is only ever information.
    let walk = "let e = document; for (const s of WAY) e = s === 'shadow' ? e.shadowRoot : s === 'frame' ? e.contentDocument : e.children[s];"
        .replace("WAY", &taken["way"].to_string());
    let read = script(id, false, format!("{walk}\nreturn JSON.stringify({}.call(e) ?? null);", READ.trim().trim_end_matches(';')), WAIT).await?;
    let info = shape(&read).ok_or(NO)?;
    let rect = rect_of(&info);
    let turn = on(|a| {
        a.pick.turn += 1;
        a.pick.turn
    })
    .await?;
    let Some((page, zoom)) = on(move |a| a.page_place(id)).await? else { return Err("The tab was closed.".into()) };
    let jpeg = match around(rect, page, zoom) {
        Some(part) => picture(id, Some(part), 1000., 0.8).await,
        None => None,
    };
    let (tell, traced) = watch::channel(false);
    let (first, source, below) = (info.clone(), info["source"].clone(), taken["below"].as_u64().unwrap_or(0) > 0);
    let there = on(move |a| {
        if a.pick.turn != turn || a.pick.tab != Some(id) {
            return false;
        }
        a.pick.held = Some(Held { info, picture: jpeg, set: Map::new(), words: None, traced });
        a.lift();
        // Beside the element, or beside the phone it is on.
        let at = match a.phone_at(id).map(|i| a.beside(i)) {
            Some(p) => json!({ "x": p.x, "y": p.y, "width": p.width, "height": p.height }),
            None => json!({ "x": page.x + rect.x * zoom, "y": page.y + rect.y * zoom, "width": rect.width * zoom, "height": rect.height * zoom }),
        };
        let mut told = describe(&first);
        for (key, value) in [
            ("words", &first["words"]),
            ("plain", &first["plain"]),
            ("flex", &first["flex"]),
            ("sides", &first["sides"]),
            ("styles", &first["styles"]),
            ("up", &first["parent"]),
        ] {
            told[key] = value.clone();
        }
        (told["down"], told["at"]) = (below.into(), at);
        a.tell("picked", &told);
        true
    });
    if there.await? {
        WORK.spawn(outline(id, turn));
        WORK.spawn(async move {
            let source = trace(id, source).await;
            let _ = on(move |a| {
                if let Some(held) = a.pick.held.as_mut().filter(|_| a.pick.turn == turn) {
                    held.info["source"] = source;
                    let told = describe(&held.info);
                    a.tell("traced", &told);
                }
            })
            .await;
            tell.send_replace(true);
        });
    }
    Ok(())
}

/// Keeps the line around the element, also while the page moves it or you change its size.
async fn outline(id: u32, turn: u32) {
    while on(move |a| a.pick.turn == turn && a.pick.editing).await == Ok(true) {
        if let Ok(now) = own(id, "now()".into()).await {
            let shown = on(move |a| {
                if let Some(glass) = a.pick.glass.as_ref().filter(|_| a.pick.turn == turn && a.pick.editing) {
                    glass.show(part_of(&now).map(|p| Part { label: None, ..p }));
                }
            });
            let _ = shown.await;
        }
        sleep(Duration::from_millis(120)).await;
    }
}

/// The part of the page for the picture: the element with a little around it, as far as it can be seen.
fn around(r: Place, page: Place, zoom: f64) -> Option<Place> {
    const M: f64 = 14.;
    let (x, y) = ((r.x * zoom - M).round().max(0.), (r.y * zoom - M).round().max(0.));
    let width = (page.width - x).min(((r.x + r.width) * zoom + M).round() - x);
    let height = (page.height - y).min(((r.y + r.height) * zoom + M).round() - y);
    (width > 4. && height > 4.).then_some(Place { x, y, width, height })
}

fn part_of(v: &Value) -> Option<Part> {
    let sides = |key: &str| [0, 1, 2, 3].map(|i| num(&v[key][i]));
    v.is_object().then(|| Part {
        at: rect(v),
        border: sides("border"),
        padding: sides("padding"),
        label: Some(format!("{}   {}", v["name"].as_str().unwrap_or_default(), v["size"].as_str().unwrap_or_default())),
    })
}

fn rect(v: &Value) -> Place {
    Place { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }
}

fn rect_of(info: &Value) -> Place {
    rect(&info["rect"])
}

fn describe(i: &Value) -> Value {
    json!({ "tag": i["tag"], "name": i["name"], "components": i["components"], "source": if i["source"].is_object() { place(&i["source"]) } else { String::new() } })
}

// ---- trying a change ----
const LOOKS: [&str; 5] = ["font-size", "font-weight", "color", "background-color", "text-align"];
const SIDES: [&str; 12] = [
    "row-gap",
    "column-gap",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "margin-top",
    "margin-bottom",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
];

/// What you can try out, and what each may be set to.
fn may_try(what: &str, value: &str) -> bool {
    match what {
        "font-weight" => matches!(value.as_bytes(), [b'1'..=b'9', b'0', b'0']),
        "color" | "background-color" => value.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())),
        "text-align" => matches!(value, "left" | "center" | "right"),
        _ if what == "font-size" || SIDES.contains(&what) => {
            let Some(n) = value.strip_suffix("px") else { return false };
            let (whole, part) =
                n.strip_prefix('-').unwrap_or(n).split_once('.').map_or_else(|| (n.strip_prefix('-').unwrap_or(n), None), |(a, b)| (a, Some(b)));
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            digits(whole) && whole.len() < 5 && part.is_none_or(digits)
        }
        _ => false,
    }
}

async fn change(d: Value) -> Result<(), String> {
    let todo = on(move |a| {
        let id = a.pick.tab?;
        let held = a.pick.held.as_mut()?;
        let mut list = Vec::new();
        for (k, v) in d["set"].as_object().into_iter().flatten() {
            if may_try(k, v.as_str().unwrap_or_default()) {
                held.set.insert(k.clone(), v.clone());
            } else if v.is_null() && LOOKS.contains(&k.as_str()) | SIDES.contains(&k.as_str()) {
                held.set.shift_remove(k);
            } else {
                continue;
            }
            list.push(json!([k, v]));
        }
        let mut todo = if list.is_empty() { Vec::new() } else { vec![format!("set({})", json!(list))] };
        if let Some(words) = d["words"].as_str().filter(|_| held.info["plain"] == true) {
            let words = cut(words, 2000);
            held.words = (held.info["words"] != *words).then_some(words);
            todo.push(format!("say({})", json!(held.words)));
        }
        Some((id, todo))
    });
    let Some((id, todo)) = todo.await? else { return Ok(()) };
    for what in todo {
        let _ = own(id, what).await; // the page may have moved on; the comment still counts
    }
    Ok(())
}

async fn undo(id: u32) {
    let tried = on(|a| {
        let Some(held) = a.pick.held.as_mut() else { return false };
        held.words = None;
        held.set.clear();
        true
    });
    if tried.await == Ok(true) {
        let _ = own(id, "undo()".into()).await;
    }
}

fn before(info: &Value, what: &str) -> String {
    match info["sides"][what].as_f64() {
        Some(n) => format!("{}px", (n * 100. + 0.5).floor() / 100. + 0.),
        None => info["styles"][what].as_str().unwrap_or_default().into(),
    }
}

/// Keeps the comment. What it gives is what is missing, if anything is.
async fn save(comment: String) -> Result<Option<&'static str>, String> {
    let comment = cut(tidy(&comment).trim(), 4000);
    let Some(id) = at_step(true).await? else { return Ok(None) };
    let words = comment.clone();
    let traced = on(move |a| {
        let held = a.pick.held.as_ref()?;
        Some((!words.is_empty() || !changes(held).is_empty(), held.traced.clone()))
    });
    let Some((enough, mut traced)) = traced.await? else { return Ok(None) };
    if !enough {
        return Ok(Some("Write what should change first."));
    }
    let _ = timeout(Duration::from_millis(1500), traced.wait_for(|t| *t)).await;
    let saved = on(move |a| {
        let (t, held) = (a.acting(id)?, a.pick.held.as_ref()?);
        let (mut element, r) = (held.info.as_object()?.clone(), rect_of(&held.info));
        for gone in ["words", "sides", "rect", "plain", "parent", "flex"] {
            element.shift_remove(gone);
        }
        element.insert("size".into(), json!({ "width": r.width.round() as i64, "height": r.height.round() as i64 }));
        let port = port_of(t.url).filter(|_| is_local(t.url));
        let apps = a.known(t.space).and_then(|k| k.apps.as_deref()).unwrap_or_default();
        let folder = apps.iter().find(|x| Some(x.port) == port.map(f64::from)).map(|x| x.path.clone()).unwrap_or_default();
        let note = json!({
            "author": "person", "comment": comment, "changes": changes(held), "space": t.space, "place": a.machine_of(t.space), "url": clean_url(t.url),
            "title": line(&json!(t.title), 120), "port": port, "folder": folder, "element": element,
        });
        let jpeg = held.picture.clone();
        Some(a.notes.add(note.as_object()?.clone(), jpeg.as_deref()))
    });
    let n = saved.await?;
    undo(id).await;
    if let Some(n) = n {
        on(move |a| a.toast(&format!("Comment {n} saved"), None)).await?;
    }
    again().await?;
    Ok(None)
}

fn changes(held: &Held) -> Vec<Value> {
    let mut all: Vec<Value> =
        held.set.iter().map(|(k, v)| json!({ "what": k, "from": before(&held.info, k), "to": v })).filter(|c| c["from"] != c["to"]).collect();
    if let Some(words) = &held.words {
        all.push(json!({ "what": "text", "from": cut(held.info["words"].as_str().unwrap_or_default(), 400), "to": cut(&tidy(words), 400) }));
    }
    all
}

async fn cancel() -> Result<(), String> {
    match at_step(true).await? {
        Some(id) => {
            undo(id).await;
            again().await
        }
        None => stop().await,
    }
}

/// Brings back the part of the page a comment is about.
async fn show(note: u64) -> Result<(), String> {
    let Some((url, space, selector)) = on(move |a| {
        let n = a.notes.get(note)?;
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Some((text(&n["url"]), text(&n["space"]), text(&n["element"]["selector"])))
    })
    .await?
    else {
        return Ok(());
    };
    stop().await?;
    let id = on(move |a| {
        let bare = |u: &str| u.split('#').next().unwrap_or_default().to_string();
        let there = a.tabs.iter().find(|t| !t.url.is_empty() && t.space == space && bare(&clean_url(&t.url)) == bare(&url)).map(|t| t.id);
        match there {
            Some(id) if a.current().is_none_or(|i| a.tabs[i].id != id) => a.select(id),
            Some(_) => {}
            None => {
                if let Some(why) = a.open(&url, How { fresh: true, space: Some(space), ..How::default() }) {
                    return Err(why);
                }
            }
        }
        Ok(a.current().map(|i| a.tabs[i].id))
    });
    let Some(id) = id.await?? else { return Ok(()) };
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end && on(move |a| a.at(id).and_then(|i| a.tabs[i].view.as_ref()).is_some_and(engine::View::loading)).await? {
        sleep(Duration::from_millis(100)).await;
    }
    let found = own(id, format!("find({})", json!(selector))).await.ok().and_then(|v| part_of(&v)).ok_or(GONE)?;
    let turn = on(move |a| {
        let view = a.at(id).and_then(|i| a.tabs[i].view.as_ref())?;
        let glass = Glass::over(a.main, view, Rc::new(|_| {}));
        glass.show(Some(found));
        a.pick.glass = Some(glass);
        a.pick.turn += 1;
        Some(a.pick.turn)
    });
    let turn = turn.await?;
    WORK.spawn(async move {
        sleep(Duration::from_millis(2600)).await;
        let _ = on(move |a| {
            if Some(a.pick.turn) == turn {
                a.pick.glass = None;
            }
        })
        .await;
    });
    Ok(())
}

// ---- in the app ----
impl App {
    /// '' or 'picking' or 'editing', as the screens call it.
    pub fn picking(&self) -> &'static str {
        // The page in front, or one on a phone, which you can always see.
        let there = |id: u32| self.current().is_some_and(|i| self.tabs[i].id == id) || self.phone_at(id).is_some();
        let here = self.pick.ready && self.pick.tab.is_some_and(there) && self.pick.glass.as_ref().is_some_and(Glass::is_there);
        match (here, self.pick.editing) {
            (false, _) => "",
            (_, true) => "editing",
            _ => "picking",
        }
    }

    /// Whether you point at the phone of the page in front.
    pub fn picks_phone(&self) -> bool {
        let phone = self.current().and_then(|i| self.phone_of(self.tabs[i].id)).map(|i| self.phones[i].id);
        phone.is_some() && self.pick.tab == phone && !self.picking().is_empty()
    }

    /// Called after every change. Leaving the page ends it.
    pub fn follow_pick(&self) {
        if self.pick.tab.is_some() && self.picking().is_empty() {
            in_turn(async {
                let left = on(|a| a.pick.tab.is_some() && a.picking().is_empty()).await?;
                if left { stop().await } else { Ok(()) }
            });
        }
    }

    /// The keyboard belongs to the pane while you point.
    pub fn focus_pick(&self) -> bool {
        let phone = self.pick.tab.is_some_and(|id| self.phone_at(id).is_some());
        let glass = self.pick.glass.as_ref().filter(|_| !phone && self.picking() == "picking");
        glass.map(|g| g.take(true)).is_some()
    }

    fn point(&mut self) {
        self.pick.spot = None;
        if let Some(phone) = self.pick.tab.filter(|&id| self.phone_at(id).is_some()) {
            self.bring(Some(phone));
        }
        if let Some(glass) = &self.pick.glass {
            glass.show(None);
            glass.take(true);
        }
    }

    /// The card lies over the page while you write.
    fn lift(&mut self) {
        if let Some(glass) = &self.pick.glass {
            glass.take(false);
        }
        // The comment is written in the app's own window, also for a phone.
        if self.pick.tab.is_some_and(|id| self.phone_at(id).is_some()) {
            self.bring(None);
        }
        self.raised = true;
        self.layout();
        self.window.focus(&self.ui);
    }

    fn lower(&mut self) {
        self.raised = false;
        self.layout();
    }

    fn page_place(&self, id: u32) -> Option<(Place, f64)> {
        let view = self.acting(id)?.view?;
        Some((self.phone_at(id).map_or_else(|| view.place(), |i| self.page_on(i)), view.zoomed()))
    }

    fn touch(&mut self, what: Touch) {
        if self.picking() != "picking" {
            return;
        }
        match what {
            Touch::Escape => in_turn(stop()),
            Touch::Press(x, y) => in_turn(choose(x, y)),
            Touch::Leave => {
                self.pick.spot = None;
                self.pick.glass.iter().for_each(|g| g.show(None));
            }
            Touch::Move(x, y) => {
                self.pick.spot = Some((x, y));
                self.look_there();
            }
        }
    }

    /// Asks the page what is under the mouse: one question at a time, however fast the mouse goes.
    fn look_there(&mut self) {
        let (Some(id), Some((x, y)), false) = (self.pick.tab, self.pick.spot, self.pick.asking) else { return };
        self.pick.asking = true;
        let turn = self.pick.turn;
        WORK.spawn(async move {
            let found = own(id, format!("look({x}, {y})")).await.unwrap_or_default();
            let _ = on(move |a| {
                if a.pick.turn != turn {
                    return;
                }
                a.pick.asking = false;
                if a.picking() != "picking" || a.pick.spot.is_none() {
                    return;
                }
                a.pick.glass.iter().for_each(|g| g.show(part_of(&found)));
                if a.pick.spot != Some((x, y)) {
                    a.look_there();
                }
            })
            .await;
        });
    }

    /// For tests: the mouse, and what is drawn over the page.
    pub fn mouse(&self, x: f64, y: f64, press: bool, phone: bool) {
        match self.phones.first().filter(|_| phone) {
            Some(_) => self.mouse_on_phone(x, y, press),
            None => self.window.mouse(x, y, press),
        }
    }

    pub fn glass(&self) -> Option<Vec<u8>> {
        self.pick.glass.as_ref()?.picture()
    }

    pub fn act_on_notes(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        let id = d.as_u64().or_else(|| d["id"].as_u64()).unwrap_or(0);
        let text = cut(d["text"].as_str().unwrap_or_default().trim(), 4000);
        match kind {
            "pick" => {
                self.start_pick(self.current().map(|i| self.tabs[i].id));
            }
            "pickStop" => in_turn(stop()),
            "pickCancel" => in_turn(cancel()),
            "pickMove" => in_turn(go(if d == "down" { "down" } else { "up" })),
            "pickTry" => in_turn(change(d.clone())),
            "pickSave" => {
                let comment = d.as_str().unwrap_or_default().to_string();
                let reply = self.reply.take().map(|r| self.hold(r));
                in_turn(async move {
                    let said = save(comment).await;
                    let answer = json!(said.as_ref().ok().copied().flatten());
                    on(move |a| reply.iter().for_each(|&r| a.give(r, &answer))).await?;
                    said.map(|_| ())
                });
            }
            "notes" => return Some(Ok(Some(self.all_notes()))),
            "noteShow" => in_turn(show(id)),
            "noteDone" => self.notes.mark(id, d["done"] == true),
            "noteEdit" if !text.is_empty() => self.notes.edit(id, &text),
            "noteAnswer" if !text.is_empty() => self.notes.answer(id, &text),
            "noteEdit" | "noteAnswer" => {}
            "noteDelete" => self.notes.remove(id),
            "notesClear" => self.notes.clear_if(|n| n["status"] == "done"),
            "notesDrop" => self.drop_notes(),
            "copyPrompt" => {
                engine::copy(
                    self.main,
                    &format!(
                        "Read my open comments in {} with list_comments, then each one with get_comment. Make the changes in this project, check them in the browser, and mark each comment needs_check.",
                        crate::screens::NAME
                    ),
                );
                self.toast("Copied. Paste it into your AI tool.", None);
            }
            _ => return None,
        }
        self.push();
        Some(Ok(None))
    }

    /// Points at a page, in a tab or on a phone. The same page once more ends it.
    pub fn start_pick(&self, id: Option<u32>) {
        let same = self.pick.tab.is_some() && self.pick.tab == id;
        in_turn(async move { if same { stop().await } else { start(id).await } });
    }

    fn all_notes(&self) -> Value {
        let known = |space: &str| self.store.now.order.iter().any(|n| n == space);
        let one = |n: &Value| {
            let mut out = n.clone();
            let (space, source) = (n["space"].as_str().unwrap_or_default(), &n["element"]["source"]);
            out["state"] = state_of(n["status"].as_str().unwrap_or_default()).into();
            out["label"] = if known(space) { self.label(space).into() } else { n["place"].clone() };
            out["local"] = (known(space) && self.is_local(space)).into();
            out["shown"] = pretty(n["url"].as_str().unwrap_or_default()).into();
            out["made"] = if source.is_object() { place(source) } else { String::new() }.into();
            let shot = if n["picture"] == true { n["id"].as_u64().and_then(|id| self.notes.picture(id)) } else { None };
            out["shot"] =
                if n["picture"] == true { format!("data:image/jpeg;base64,{}", STANDARD.encode(shot.unwrap_or_default())) } else { String::new() }.into();
            out
        };
        self.notes.list.iter().rev().map(one).collect()
    }

    fn drop_notes(&self) {
        let n = self.notes.list.len();
        if n == 0 {
            return;
        }
        let text = if n == 1 { "Delete the comment?".into() } else { format!("Delete all {n} comments?") };
        let q = Question {
            text: &text,
            detail: "Their pictures are deleted too. This cannot be undone.",
            buttons: &["Delete", "Cancel"],
            usual: 1,
            escape: 1,
            warning: true,
        };
        self.question(&q, |answer| {
            if answer == 0 {
                on_app(|a| {
                    a.notes.clear_if(|_| true);
                    a.push();
                });
            }
        });
    }
}

// ---- what comes back from the page could be anything, whatever our own code in there meant to send ----
fn num(v: &Value) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.).clamp(-1e5, 1e5)
}

/// A number as JavaScript writes it: 120 and not 120.0.
fn plain_num(n: f64) -> Value {
    if n.fract() == 0. { json!(n as i64) } else { json!(n) }
}

fn line(v: &Value, n: usize) -> String {
    cut(one_line(&tidy(&redact(v.as_str().unwrap_or_default()))).trim(), n)
}

fn dict(v: &Value, f: impl Fn(&Value) -> Value) -> Value {
    v.as_object().into_iter().flatten().take(40).map(|(k, v)| (line(&json!(k), 40), f(v))).collect::<Map<_, _>>().into()
}

fn shape(i: &Value) -> Option<Value> {
    if !i.is_object() {
        return None;
    }
    let numbers = |v: &Value| dict(v, |n| plain_num(num(n)));
    let long = |v: &Value, n: usize| cut(&tidy(&redact(v.as_str().unwrap_or_default())), n);
    let (s, r, plain) = (&i["source"], rect(&i["rect"]), i["plain"] == true);
    let whole = |v: &Value| v.as_f64().filter(|n| n.fract() == 0. && n.abs() < 9e15).map(|n| n as i64);
    let source = s["file"].is_string().then(|| {
        json!({ "file": line(&s["file"], 300), "line": whole(&s["line"]), "column": whole(&s["column"]), "built": s["built"] == true, "exact": s["exact"] == true,
            "at": s["at"].as_str().map(|a| cut(a, 500)) })
    });
    let components: Vec<String> = i["components"].as_array().into_iter().flatten().take(6).map(|c| line(c, 60)).filter(|c| !c.is_empty()).collect();
    Some(json!({
        "tag": line(&i["tag"], 40), "id": line(&i["id"], 80), "classes": line(&i["classes"], 600), "role": line(&i["role"], 40), "name": line(&i["name"], 120),
        "text": line(&i["text"], 400), "selector": cut(&tidy(i["selector"].as_str().unwrap_or_default()), 500), "html": long(&i["html"], 1600), "framework": line(&i["framework"], 20),
        "components": components, "source": source, "styles": dict(&i["styles"], |v| line(v, 160).into()), "sides": numbers(&i["sides"]), "flex": i["flex"] == true, "plain": plain,
        "words": if plain { cut(&tidy(i["words"].as_str().unwrap_or_default()), 2000) } else { String::new() }, "parent": i["parent"] == true,
        "inFrame": i["inFrame"] == true, "inShadow": i["inShadow"] == true,
        "rect": { "x": plain_num(r.x), "y": plain_num(r.y), "width": plain_num(r.width), "height": plain_num(r.height) }, "view": numbers(&i["view"]),
    }))
}

/// React says where in the running script an element was made. The script's source map turns that into the line you wrote.
async fn trace(id: u32, source: Value) -> Value {
    let Value::Object(mut s) = source else { return Value::Null };
    let (built, at) = (s.shift_remove("built") == Some(json!(true)), s.shift_remove("at"));
    let given = s["file"].as_str().unwrap_or_default().to_string();
    let file = plain_file(&given).unwrap_or(given);
    s.insert("file".into(), json!(file));
    let Some(at) = at.as_ref().and_then(Value::as_str).filter(|_| built) else { return s.into() };
    let found = find_line(id, at).await;
    let (l, c) = found.as_ref().map_or((Value::Null, Value::Null), |o| (plain_num(o.1), plain_num(o.2)));
    if let Some((true_file, ..)) = found.filter(|o| o.0.contains(['/', '\\'])) {
        s.insert("file".into(), line(&json!(true_file), 300).into());
    }
    s.insert("line".into(), l);
    s.insert("column".into(), c);
    s.into()
}

async fn find_line(id: u32, at: &str) -> Option<(String, f64, f64)> {
    let mut parts = at.rsplitn(3, ':');
    let (column, row) = (parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?);
    let script_at = Url::parse(parts.next()?).ok()?;
    let page = on(move |a| a.acting(id).map(|t| t.url.to_string())).await.ok()??;
    // Only from the page's own site.
    let same = |u: &Url| Url::parse(&page).is_ok_and(|p| p.origin().is_tuple() && p.origin() == u.origin());
    if !same(&script_at) {
        return None;
    }
    let code = get(id, &script_at).await?;
    let link = map_url(&code)?.to_string();
    let to = script_at.join(&link).ok()?;
    let text = if to.scheme() == "data" {
        let (head, body) = link.split_once(',')?;
        if head.contains(";base64") { String::from_utf8(STANDARD.decode(body).ok()?).ok()? } else { body.into() }
    } else if same(&to) {
        get(id, &to).await?
    } else {
        return None;
    };
    // A big map takes a while to read, and other work goes on in the meantime.
    let found = tokio::task::spawn_blocking(move || {
        let o = original(&serde_json::from_str(&text).ok()?, row.into(), column.into())?;
        Some((plain_file(&o.file).unwrap_or(o.file), o.line, o.column))
    });
    found.await.ok()?
}

/// A file of the page's own site, fetched by the page itself: with its cookies, along its way, and never from somewhere else.
async fn get(id: u32, url: &Url) -> Option<String> {
    const FETCH: &str = "const r = await fetch(URL_, { signal: AbortSignal.timeout(3000), credentials: 'include' }); if (!r.ok || new URL(r.url).origin !== location.origin) return 'null';
        const from = r.body.getReader(), all = []; let n = 0; for (;;) { const { done, value } = await from.read(); if (done) break; if ((n += value.length) > 2e7) { from.cancel(); return 'null'; } all.push(value); }
        return JSON.stringify(await new Blob(all).text());";
    let text = script(id, true, FETCH.replace("URL_", &json!(url.as_str()).to_string()), WAIT).await.ok()?;
    text.as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_changes_are_tried() {
        let good =
            [("font-size", "13.3px"), ("margin-top", "-12px"), ("color", "#Ff00aa"), ("font-weight", "700"), ("text-align", "center"), ("row-gap", "0px")];
        let bad = [
            ("font-size", "13"),
            ("font-size", "12345px"),
            ("font-size", "1.px"),
            ("font-size", "--1px"),
            ("color", "red"),
            ("color", "#ff00aé"),
            ("font-weight", "750"),
            ("text-align", "justify"),
            ("position", "1px"),
            ("background-color", "url(x)"),
        ];
        assert!(good.iter().all(|(k, v)| may_try(k, v)));
        assert!(bad.iter().all(|(k, v)| !may_try(k, v)));
    }

    #[test]
    fn a_page_can_send_anything() {
        for odd in [json!(null), json!([1]), json!("x"), json!(3)] {
            assert!(shape(&odd).is_none());
        }
        let i = shape(&json!({
            "tag": "b\n\u{202e}utton", "name": 5, "html": "<a href=\"x?token=abcdef123456\">", "rect": { "x": 1e99, "y": "no", "width": 120, "height": 20.5 }, "plain": true,
            "words": "Hi\u{200b} there", "source": { "file": "a.tsx", "line": 1.5, "column": 3, "built": true }, "components": ["A", "", 4, "B"], "sides": { "font-size": 12.345 }, "styles": { "color": "red" },
        }))
        .unwrap();
        assert_eq!((i["tag"].as_str(), i["name"].as_str(), i["words"].as_str()), (Some("b utton"), Some(""), Some("Hi there")));
        assert_eq!(i["rect"].to_string(), r#"{"x":100000,"y":0,"width":120,"height":20.5}"#);
        assert_eq!(i["source"], json!({ "file": "a.tsx", "line": null, "column": 3, "built": true, "exact": false, "at": null }));
        assert_eq!((&i["components"], before(&i, "font-size"), before(&i, "color")), (&json!(["A", "B"]), "12.35px".into(), "red".into()));
        assert!(!i["html"].to_string().contains("abcdef123456"));
    }

    #[test]
    fn the_picture_stays_inside_the_page() {
        let page = Place { x: 250., y: 60., width: 800., height: 600. };
        let r = |x, y, width, height| Place { x, y, width, height };
        assert_eq!(around(r(5., 100., 50., 20.), page, 1.), Some(r(0., 86., 69., 48.)));
        assert_eq!(around(r(700., 500., 300., 300.), page, 1.25), None);
        assert_eq!(around(r(0., -500., 50., 20.), page, 1.), None);
    }
}
