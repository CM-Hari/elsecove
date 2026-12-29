//! What a tool does in a page: it reads, clicks and types like a person, and takes a picture. And what a page writes to its console.
use super::{Glass, Layer, View, shot, stage::Stage, view::words};
use crate::common::Place;
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::RefCell, collections::HashMap, time::Instant};
use webkit6::{WebView, prelude::*};

pub(super) const CONSOLE: &str = include_str!("../console.js");
/// Linux lets no program make up a mouse or a keyboard, so these scripts do in the page what a click or a key would do.
const PRESS: &str = include_str!("press.js");
const KEY: &str = include_str!("key.js");

/// The keys a tool may press, and what each does by itself: WebKit's name for it when text is being written.
const KEYS: [(&str, &str); 13] = [
    ("Enter", "InsertNewline"),
    ("Escape", ""),
    ("Tab", ""),
    ("Backspace", "DeleteBackward"),
    ("Space", ""),
    ("PageUp", "MovePageUp"),
    ("PageDown", "MovePageDown"),
    ("End", "MoveToEndOfLine"),
    ("Home", "MoveToBeginningOfLine"),
    ("ArrowLeft", "MoveLeft"),
    ("ArrowUp", "MoveUp"),
    ("ArrowRight", "MoveRight"),
    ("ArrowDown", "MoveDown"),
];

/// The names of those keys.
pub fn keys() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|k| k.0)
}

thread_local! { static TOUCHED: RefCell<HashMap<usize, Instant>> = RefCell::default(); }

fn in_page(web: &WebView, body: &str, with: Option<glib::VariantDict>, done: impl Fn(Result<String, String>) + 'static) {
    let with = with.map(|w| w.end());
    web.call_async_javascript_function(body, with.as_ref(), Some("own"), None, None::<&gio::Cancellable>, move |got| done(words(got)));
}

/// `x` and `y` are the page's own pixels.
fn press(web: &WebView, x: f64, y: f64, click: bool) {
    let with = glib::VariantDict::new(None);
    with.insert("x", x);
    with.insert("y", y);
    // WebKit takes numbers and texts here, but no `bool`.
    with.insert("click", i32::from(click));
    web.grab_focus();
    in_page(web, PRESS, Some(with), |_| {});
}

/// For tests: the mouse at this place of the window.
pub(super) fn reach_in(stage: &Stage, x: f64, y: f64, click: bool) {
    let mut at = stage.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = at {
        let on = stage.compute_point(&widget, &gtk::graphene::Point::new(x as f32, y as f32)).map(|p| (f64::from(p.x()), f64::from(p.y())));
        let Some((x, y)) = on else { return };
        if Glass::touch(&widget, x, y, click) {
            return;
        }
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if click {
                button.emit_clicked();
            }
            return;
        }
        if let Some(web) = widget.downcast_ref::<WebView>() {
            let zoom = web.zoom_level();
            return press(web, x / zoom, y / zoom, click);
        }
        at = widget.parent();
    }
}

impl View {
    /// Remembers when the person last clicked or typed in this page. What a tool does goes straight to the page, so it is never counted here.
    pub(super) fn watch_touches(&self) {
        let ears = gtk::EventControllerLegacy::new();
        ears.set_propagation_phase(gtk::PropagationPhase::Capture);
        let page = self.web.as_ptr() as usize;
        ears.connect_event(move |_, event| {
            if matches!(event.event_type(), gdk::EventType::ButtonPress | gdk::EventType::KeyPress | gdk::EventType::TouchBegin) {
                TOUCHED.with_borrow_mut(|t| t.insert(page, Instant::now()));
            }
            glib::Propagation::Proceed
        });
        self.web.add_controller(ears);
    }

    /// Runs the body of an async function in the page and gives the text it returns, or why it failed. In our own world the page sees nothing of it and cannot change
    /// what it finds there. Only what the page itself has to say, such as the names of its components, needs the page's world; that is to be trusted as little as the page.
    pub fn run(&self, own: bool, body: &str, done: impl Fn(Result<String, String>) + 'static) {
        self.web.call_async_javascript_function(body, None, own.then_some("own"), None, None::<&gio::Cancellable>, move |got| done(words(got)));
    }

    /// When the person last clicked or typed in this page.
    pub fn touched(&self) -> Option<Instant> {
        TOUCHED.with_borrow(|t| t.get(&(self.web.as_ptr() as usize)).copied())
    }

    pub(super) fn forget_touches(&self) {
        // When the app ends, the list may be gone before the last page is.
        let _ = TOUCHED.try_with(|t| t.borrow_mut().remove(&(self.web.as_ptr() as usize)));
    }

    /// How much bigger than itself the page is shown.
    pub fn zoomed(&self) -> f64 {
        self.web.zoom_level()
    }

    /// Where it is in the window.
    pub fn place(&self) -> Place {
        let stage = self.outer().parent().and_downcast::<Stage>();
        stage.and_then(|s| s.place_of(self.outer())).unwrap_or(Place { x: 0., y: 0., width: self.outer().width().into(), height: self.outer().height().into() })
    }

    /// Clicks there, in the page's own pixels.
    pub fn press(&self, x: f64, y: f64) {
        press(&self.web, x, y, true);
    }

    /// Puts text where the cursor is, or in place of what is selected.
    pub fn insert(&self, text: &str) {
        self.web.grab_focus();
        self.web.execute_editing_command_with_argument("InsertText", text);
    }

    /// Presses one of the `keys`. False if there is none with that name.
    pub fn key(&self, name: &str) -> bool {
        let Some((name, command)) = KEYS.iter().find(|k| k.0 == name) else { return false };
        self.web.grab_focus();
        let with = glib::VariantDict::new(None);
        with.insert("name", *name);
        let web = self.web.clone();
        // The page may keep the key for itself. Otherwise the script does what the key does, or says that WebKit should.
        in_page(&self.web, KEY, Some(with), move |answer| {
            if answer.as_deref() == Ok("write") && !command.is_empty() {
                web.execute_editing_command(command);
            }
        });
        true
    }

    /// A JPEG of the page, or of a part of it, at most this many pixels wide. `quality` goes from 0 to 1.
    pub fn jpeg(&self, part: Option<Place>, most: f64, quality: f64, done: impl Fn(Option<Vec<u8>>) + 'static) {
        let (width, scale) = (part.map_or(self.web.width().into(), |p| p.width), f64::from(self.web.scale_factor()));
        self.texture(part, move |got, k| done(got.and_then(|t| shot::part(&t, part, k, (width * scale).min(most))).and_then(|t| shot::jpeg(&t, quality))));
    }
}
