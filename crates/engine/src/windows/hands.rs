//! What a tool does in a page: it reads, clicks and types like a person, and takes a picture. And what a page writes to its console.
use super::{
    View, shot,
    web::{Live, OWN, Web},
};
use crate::common::Place;
use serde_json::json;
use std::{rc::Rc, time::Instant};

pub(super) const CONSOLE: &str = include_str!("../console.js");

/// The keys a tool may press: their names, the names of the places on the keyboard, their numbers and what they write.
const KEYS: [(&str, &str, u32, &str); 13] = [
    ("Enter", "Enter", 13, "\r"),
    ("Escape", "Escape", 27, ""),
    ("Tab", "Tab", 9, ""),
    ("Backspace", "Backspace", 8, ""),
    ("Space", "Space", 32, " "),
    ("PageUp", "PageUp", 33, ""),
    ("PageDown", "PageDown", 34, ""),
    ("End", "End", 35, ""),
    ("Home", "Home", 36, ""),
    ("ArrowLeft", "ArrowLeft", 37, ""),
    ("ArrowUp", "ArrowUp", 38, ""),
    ("ArrowRight", "ArrowRight", 39, ""),
    ("ArrowDown", "ArrowDown", 40, ""),
];

/// The names of those keys.
pub fn keys() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|k| k.0)
}

/// `x` and `y` are the page's own pixels.
fn press(web: &Rc<Web>, live: &Live, x: f64, y: f64) {
    web.play(live);
    for (what, button, count) in [("mouseMoved", "none", 0), ("mousePressed", "left", 1), ("mouseReleased", "left", 1)] {
        web.cdp(live, "Input.dispatchMouseEvent", json!({ "type": what, "x": x, "y": y, "button": button, "clickCount": count }), |_| {});
    }
}

impl View {
    /// Runs the body of an async function in the page and gives the text it returns, or why it failed. In our own world the page sees nothing of it and cannot change
    /// what it finds there. Only what the page itself has to say, such as the names of its components, needs the page's world; that is to be trusted as little as the page.
    pub fn run(&self, own: bool, body: &str, done: impl Fn(Result<String, String>) + 'static) {
        self.web.eval(own.then_some(OWN), format!("(async () => {{\n{body}\n}})()"), true, done);
    }

    /// When the person last clicked or typed in this page.
    pub fn touched(&self) -> Option<Instant> {
        self.web.touched()
    }

    /// How much bigger than itself the page is shown.
    pub fn zoomed(&self) -> f64 {
        self.web.zoomed()
    }

    /// Where it is in the window.
    pub fn place(&self) -> Place {
        let (width, height) = self.outer.size();
        self.outer.place_of().unwrap_or(Place { x: 0., y: 0., width, height })
    }

    /// Clicks there, in the page's own pixels.
    pub fn press(&self, x: f64, y: f64) {
        self.web.when(move |web, live| press(web, live, x, y));
    }

    /// Puts text where the cursor is, or in place of what is selected.
    pub fn insert(&self, text: &str) {
        let text = text.to_string();
        self.web.when(move |web, live| {
            web.play(live);
            web.cdp(live, "Input.insertText", json!({ "text": text }), |_| {});
        });
    }

    /// Presses one of the `keys`. False if there is none with that name.
    pub fn key(&self, name: &str) -> bool {
        let Some((name, code, number, writes)) = KEYS.iter().find(|k| k.0 == name) else { return false };
        self.web.when(move |web, live| {
            web.play(live);
            let key = if *name == "Space" { " " } else { name };
            let mut down = json!({ "type": "rawKeyDown", "key": key, "code": code, "windowsVirtualKeyCode": number, "nativeVirtualKeyCode": number });
            if !writes.is_empty() {
                (down["type"], down["text"]) = ("keyDown".into(), (*writes).into());
            }
            web.cdp(live, "Input.dispatchKeyEvent", down, |_| {});
            let up = json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": number, "nativeVirtualKeyCode": number });
            web.cdp(live, "Input.dispatchKeyEvent", up, |_| {});
        });
        true
    }

    /// A JPEG of the page, or of a part of it, at most this many pixels wide. `quality` goes from 0 to 1.
    pub fn jpeg(&self, part: Option<Place>, most: f64, quality: f64, done: impl Fn(Option<Vec<u8>>) + 'static) {
        let (width, scale) = (part.map_or(self.web.node.size().0, |p| p.width), self.web.node.0.now.get().1);
        self.texture(part, move |got, part, k| done(got.and_then(|t| shot::part(&t, part, k, (width * scale).min(most))).and_then(|t| t.file(Some(quality)))));
    }
}
