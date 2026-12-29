//! What a drawn phone needs: a drawing with a hole in it, and behind the hole a page that believes it is on a phone. Its see-through window is in `window.rs`.
use super::{
    Layer, Main, Shot, View,
    page::{BESIDE, Hear, Recipe},
    run::soon,
    shot,
    stage::Stage,
    view::words,
    window,
};
use crate::common::{Display, Dress, Own, Place, Said, Site};
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::RefCell, rc::Rc};
use webkit6::{SnapshotOptions, SnapshotRegion, prelude::*};

pub fn displays(_: Main) -> Vec<Display> {
    let Some(display) = gdk::Display::default() else { return Vec::new() };
    let all = display.monitors().iter::<gdk::Monitor>().flatten().collect::<Vec<_>>();
    let place = |m: &gdk::Monitor| {
        let g = m.geometry();
        Place { x: g.x().into(), y: g.y().into(), width: g.width().into(), height: g.height().into() }
    };
    all.iter()
        .enumerate()
        .map(|(i, m)| {
            let (area, wide) = (place(m), f64::from(m.width_mm()));
            Display { id: i as u32, area, per: (80. ..3000.).contains(&wide).then_some(area.width / wide) }
        })
        .collect()
}

/// Where the mouse is, in the window you are using. Linux tells no program where it is elsewhere.
pub fn mouse(_: Main) -> (f64, f64) {
    window::front().and_then(|(w, _)| window::pointer(&w)).unwrap_or((-1., -1.))
}

/// The app is the one being used now.
pub fn active(_: Main) -> bool {
    gtk::Window::list_toplevels().iter().any(|w| w.downcast_ref::<gtk::Window>().is_some_and(|w| w.is_active()))
}

/// The time as it stands in the name of a picture: 2026-01-31 at 09.41.00.
pub fn stamp() -> String {
    glib::DateTime::now_local().and_then(|t| t.format("%Y-%m-%d at %H.%M.%S")).map(|s| s.to_string()).unwrap_or_default()
}

pub fn dark(_: Main) -> bool {
    gtk::Settings::default().is_some_and(|s| window::is_dark(&s))
}

#[derive(Default)]
struct Gap {
    hole: Option<Place>,
    covers: Vec<Place>,
}

impl Gap {
    fn shows_page(&self, x: f64, y: f64) -> bool {
        let on = |r: &Place| x >= r.x && y >= r.y && x < r.x + r.width && y < r.y + r.height;
        self.hole.as_ref().is_some_and(on) && !self.covers.iter().any(on)
    }
}

/// The drawing around the page. It lies over the page, and lets clicks through where the page can be seen.
pub struct Drawing {
    pub view: View,
    gap: Rc<RefCell<Gap>>,
}

impl Drawing {
    pub fn new(main: Main, own: Own) -> Self {
        let view = View::own(main, own);
        view.web.set_focusable(false);
        let gap: Rc<RefCell<Gap>> = Rc::default();
        // GTK asks a widget as a whole whether it can be clicked. So the answer changes while the mouse moves over the window.
        let (outer, inside) = (view.outer.downgrade(), gap.clone());
        view.outer.connect_root_notify(move |v| {
            let Some(window) = v.root().and_downcast::<gtk::Window>() else { return };
            let (outer, inside) = (outer.clone(), inside.clone());
            let look = gtk::EventControllerMotion::new();
            look.set_propagation_phase(gtk::PropagationPhase::Capture);
            let see = move |c: &gtk::EventControllerMotion, x: f64, y: f64| {
                let held = c.current_event_state().intersects(gdk::ModifierType::BUTTON1_MASK);
                if let Some(outer) = outer.upgrade().filter(|_| !held) {
                    outer.set_can_target(!inside.borrow().shows_page(x, y));
                }
            };
            let first = see.clone();
            look.connect_enter(move |c, x, y| first(c, x, y));
            look.connect_motion(see);
            window.add_controller(look);
        });
        Self { view, gap }
    }

    /// Where the page shows through, and what lies over it there.
    pub fn open(&self, hole: Option<Place>, covers: Vec<Place>) {
        self.gap.replace(Gap { hole, covers });
        // The mouse may rest where something else is now.
        if let Some((x, y)) = self.view.outer.root().and_downcast::<gtk::Window>().and_then(|w| window::pointer(&w)) {
            self.view.outer.set_can_target(!self.gap.borrow().shows_page(x, y));
        }
    }

    /// Whether the drawing may have the keyboard now, for an address typed on the phone.
    pub fn types(&self, yes: bool) {
        self.view.web.set_focusable(yes);
    }
}

impl Layer for Drawing {
    fn outer(&self) -> &gtk::Widget {
        self.view.outer()
    }

    fn inner(&self) -> Option<gtk::Widget> {
        self.view.inner()
    }
}

const COVER: &str = "engine-cover";

impl View {
    /// The page in a phone. `heard` gets what the scripts beside it post to `app`.
    pub fn phone(main: Main, site: &Site, heard: Rc<dyn Fn(String)>, said: Rc<dyn Fn(Said)>) -> Self {
        let said: Hear = said;
        Self::site(main, site, Recipe::of(site).phone(heard), said)
    }

    /// Light or dark is the whole app's here: WebKit has no way to give one page another.
    pub fn dress(&self, _: Main, d: &Dress) {
        if let Some(settings) = WebViewExt::settings(&self.web) {
            settings.set_user_agent(Some(d.agent));
        }
        self.ground(if d.dark { 0.071 } else { 1. });
        self.rescript(d.open, d.beside, d.teller);
    }

    /// Runs a script beside the page and gives what it answers, if that is a text.
    pub fn beside(&self, _: Main, text: &str, done: impl Fn(Option<String>) + 'static) {
        self.web.evaluate_javascript(text, Some(BESIDE), None, None::<&gio::Cancellable>, move |got| done(words(got).ok()));
    }

    /// Shows the page at this size, however wide it believes to be.
    pub fn scale(&self, k: f64) {
        if (self.web.zoom_level() - k).abs() > 1e-6 {
            self.web.set_zoom_level(k);
        }
    }

    /// WebKit takes the screen's own here.
    pub fn ratio(&self, _: f64) {}

    /// WebKit has no word for this here.
    pub fn shrinks(&self, _: f64) {}

    /// Lies behind a screen with round corners, of which the page may take only a part. Both places are the window's.
    pub fn sit(&self, screen: Place, radius: f64, page: Place) {
        if let Some(stage) = self.outer.parent().and_downcast::<Stage>() {
            stage.place(&self.outer, Some(screen));
        }
        self.round(radius);
        let at = Place { x: page.x - screen.x, y: page.y - screen.y, ..page };
        // The page, and the pane and the picture that lie over it.
        let mut child = self.outer.first_child();
        while let Some(c) = child {
            self.outer.place(&c, Some(at));
            child = c.next_sibling();
        }
    }

    /// Lays a picture over the page, exactly where it is now, so that it can change its shape unseen. Without one, takes it away.
    pub fn cover(&self, main: Main, with: Option<&Shot>) {
        let mut old = Vec::new();
        let mut child = self.outer.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            old.extend(Some(c).filter(|c| c.has_css_class(COVER)));
        }
        if let Some(shot) = with {
            let view = gtk::Picture::for_paintable(&shot.0);
            view.set_content_fit(gtk::ContentFit::Fill);
            view.set_can_shrink(true);
            view.set_can_target(false);
            view.add_css_class(COVER);
            self.outer.add(&view);
            self.outer.place(&view, self.outer.place_of(&self.web));
        }
        // GTK may be drawing them now.
        let outer = self.outer.clone();
        soon(main, move |_| old.iter().for_each(|c| outer.remove(c)));
    }

    /// The page goes on, but cannot be seen. A picture of it can still be taken.
    pub fn fade(&self, yes: bool) {
        self.outer.set_opacity(if yes { 0. } else { 1. });
    }

    pub fn mute(&self, yes: bool) {
        self.web.set_is_muted(yes);
    }

    /// Types what a key of the drawn keyboard has on it, or presses Enter or Backspace.
    pub fn letter(&self, key: &str) {
        if matches!(key, "Enter" | "Backspace") {
            self.key(key);
        } else {
            self.insert(key);
        }
    }

    /// A picture of the page, `wide` pixels across, or of a part of it that may reach beyond what is seen.
    pub fn shot(&self, _: Main, part: Option<Place>, wide: f64, done: impl Fn(Option<Shot>) + 'static) {
        self.texture(part, move |got, k| done(got.and_then(|t| shot::part(&t, part, k, wide)).map(Shot)));
    }

    /// The page's picture, and how many of its pixels go into a point of this view.
    pub(super) fn texture(&self, part: Option<Place>, done: impl Fn(Option<gdk::Texture>, f64) + 'static) {
        let (w, h) = (f64::from(self.web.width()), f64::from(self.web.height()));
        let beyond = part.is_some_and(|p| p.x < 0. || p.y < 0. || p.x + p.width > w + 1. || p.y + p.height > h + 1.);
        let region = if beyond { SnapshotRegion::FullDocument } else { SnapshotRegion::Visible };
        let k = f64::from(self.web.scale_factor());
        self.web.snapshot(region, SnapshotOptions::NONE, None::<&gio::Cancellable>, move |got| {
            let got = got.ok();
            // WebKit draws it as fine as the screen is, whatever that is.
            let k = got.as_ref().filter(|_| !beyond && w > 0.).map_or(k, |t| f64::from(t.width()) / w);
            done(got, k);
        });
    }
}
