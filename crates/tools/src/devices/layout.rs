//! Where the page sits on the screen, with the browser's bars open or shrunk after scrolling down.
use super::{Browser, Cut, Device, Duo, Kind, Os};
use crate::js::{write, write_some};
use serde::Serialize;

/// How the device is held and what the page asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct View {
    /// On its side.
    pub turned: bool,
    /// The bars are shrunk, because someone scrolled down.
    pub folded: bool,
    /// The page asked for the whole screen with `viewport-fit=cover`.
    pub cover: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Rect {
    #[serde(serialize_with = "write")]
    pub x: f64,
    #[serde(serialize_with = "write")]
    pub y: f64,
    #[serde(serialize_with = "write")]
    pub w: f64,
    #[serde(serialize_with = "write")]
    pub h: f64,
}

/// Where the page starts from the top, and how tall it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Span {
    #[serde(serialize_with = "write")]
    pub y: f64,
    #[serde(serialize_with = "write")]
    pub h: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Sides {
    #[serde(serialize_with = "write")]
    pub top: f64,
    #[serde(serialize_with = "write")]
    pub right: f64,
    #[serde(serialize_with = "write")]
    pub bottom: f64,
    #[serde(serialize_with = "write")]
    pub left: f64,
}

/// Where the browser has its bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Bar {
    Top,
    Bottom,
    Both,
}

/// Written as JSON it is exactly what the drawing in the phone window expects.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layout {
    /// The screen as it is held.
    #[serde(rename = "W", serialize_with = "write")]
    pub width: f64,
    #[serde(rename = "H", serialize_with = "write")]
    pub height: f64,
    /// Where the page is now, and with the bars open and shrunk.
    pub page: Rect,
    pub open: Span,
    pub shut: Span,
    /// How much taller the page gets when the bars shrink.
    #[serde(serialize_with = "write")]
    pub difference: f64,
    /// The parts of the page that lie under the camera or the system's own strip: now, and at most.
    pub safe: Sides,
    pub max: Sides,
    pub turned: bool,
    pub folded: bool,
    #[serde(serialize_with = "write")]
    pub status: f64,
    /// Where the column beside the page starts, on the closed iPhone Duo.
    #[serde(serialize_with = "write_some", skip_serializing_if = "Option::is_none")]
    pub side: Option<f64>,
    pub bar: Bar,
    /// The heights of the upper bar, the lower bar and the shrunk one, and of the strip for the system's gestures, where the drawing needs them.
    #[serde(serialize_with = "write_some", skip_serializing_if = "Option::is_none")]
    pub head: Option<f64>,
    #[serde(serialize_with = "write_some", skip_serializing_if = "Option::is_none")]
    pub foot: Option<f64>,
    #[serde(serialize_with = "write_some", skip_serializing_if = "Option::is_none")]
    pub small: Option<f64>,
    #[serde(serialize_with = "write_some", skip_serializing_if = "Option::is_none")]
    pub gesture: Option<f64>,
}

const NONE: Sides = Sides { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 };

/// A layout with the page as wide as the screen and nothing to keep clear of. What a device does differently is added to it.
fn make(d: &Device, view: View, bar: Bar, open: Span, shut: Span) -> Layout {
    let (width, height) = if view.turned { (d.h, d.w) } else { (d.w, d.h) };
    let at = if view.folded { shut } else { open };
    Layout {
        width,
        height,
        page: Rect { x: 0.0, y: at.y, w: width, h: at.h },
        open,
        shut,
        difference: shut.h - open.h,
        safe: NONE,
        max: NONE,
        turned: view.turned,
        folded: view.folded,
        status: 0.0,
        side: None,
        bar,
        head: None,
        foot: None,
        small: None,
        gesture: None,
    }
}

impl Layout {
    fn across(mut self, x: f64, w: f64) -> Self {
        (self.page.x, self.page.w) = (x, w);
        self
    }
    fn clear_of(mut self, safe: Sides) -> Self {
        (self.safe, self.max) = (safe, safe);
        self
    }
    fn status(mut self, status: f64) -> Self {
        self.status = status;
        self
    }
    fn bars(mut self, head: f64, foot: f64, small: f64) -> Self {
        (self.head, self.foot, self.small) = (Some(head), Some(foot), Some(small));
        self
    }
    fn strip(mut self, head: f64, gesture: f64) -> Self {
        (self.head, self.gesture) = (Some(head), Some(gesture));
        self
    }
}

/// From `y` down to `end`, counted from the top of the screen.
fn span(y: f64, end: f64) -> Span {
    Span { y, h: end - y }
}

pub fn arrange(d: &Device, browser: Browser, view: View) -> Layout {
    match (d.duo, d.os, d.kind) {
        (Some(Duo::Outer), ..) => duo_closed(d, browser, view),
        (Some(Duo::Inner), ..) if browser == Browser::Safari => duo_open(d, view),
        (_, Os::Android, Kind::Phone) => android_phone(d, view),
        (_, Os::Android, Kind::Tablet) => android_tablet(d, view),
        (_, _, Kind::Tablet) => ipad(d, browser, view),
        (_, _, Kind::Phone) if view.turned => iphone_turned(d, browser, view),
        (_, _, Kind::Phone) => iphone(d, browser, view),
    }
}

// The iPhone Duo. Closed, the camera, the clock and Safari's buttons share a column beside the page. Open, they share one bar on top.
// Safari's sizes are the ones WebKit gives; Chrome and Brave are estimates.
fn duo_closed(d: &Device, browser: Browser, view: View) -> Layout {
    let (w, h) = if view.turned { (d.h, d.w) } else { (d.w, d.h) };
    let beside = |a: Layout| {
        let mut a = a.across(if view.turned { 84.0 } else { 0.0 }, w - 84.0);
        a.side = Some(if view.turned { 0.0 } else { w - 84.0 });
        a
    };
    if browser == Browser::Safari {
        return beside(make(d, view, Bar::Bottom, span(0.0, h - 98.0), span(0.0, h - 60.0)));
    }
    if view.turned {
        let (open, shut) = turned_bars(browser);
        return beside(make(d, view, Bar::Top, span(open, h), span(shut, h)));
    }
    let (head, foot, small) = if browser == Browser::Chrome { (54.0, 68.0, 32.0) } else { (54.0, 78.0, 22.0) };
    beside(make(d, view, Bar::Both, span(head, h - foot), span(small, h))).bars(head, foot, small)
}

fn duo_open(d: &Device, view: View) -> Layout {
    let h = if view.turned { d.w } else { d.h };
    let safe = if view.cover { Sides { bottom: 34.0, ..NONE } } else { NONE };
    make(d, view, Bar::Top, span(84.0, h), span(49.0, h)).clear_of(safe)
}

fn ipad(d: &Device, browser: Browser, view: View) -> Layout {
    let (h, top) = (if view.turned { d.w } else { d.h }, d.top);
    let (open, shut) = match browser {
        Browser::Safari => (62.0, 33.0),
        Browser::Chrome => (106.0, 64.0),
        Browser::Brave => (52.0, 20.0),
    };
    let safe = if browser == Browser::Safari && view.cover { Sides { bottom: 20.0, ..NONE } } else { NONE };
    make(d, view, Bar::Top, span(top + open, h), span(top + shut, h)).clear_of(safe).status(top)
}

/// The bar of an iPhone on its side: open, and shrunk.
fn turned_bars(browser: Browser) -> (f64, f64) {
    match browser {
        Browser::Safari => (64.0, 0.0),
        Browser::Chrome => (62.0, 40.0),
        Browser::Brave => (44.0, 0.0),
    }
}

fn iphone_turned(d: &Device, browser: Browser, view: View) -> Layout {
    let (w, h) = (d.h, d.w);
    let side = if d.low > 0.0 { d.top } else { 0.0 }; // the ones with a home button have nothing at the sides
    let (open, shut) = turned_bars(browser);
    let a = make(d, view, Bar::Top, span(open, h), span(shut, h));
    if !view.cover {
        return a.across(side, w - 2.0 * side);
    }
    a.clear_of(if side > 0.0 { Sides { top: 0.0, right: side, bottom: 20.0, left: side } } else { NONE })
}

fn iphone(d: &Device, browser: Browser, view: View) -> Layout {
    let (h, top, home) = (d.h, d.top, d.low > 0.0);
    if browser == Browser::Safari {
        let less = if home { 0.0 } else { 6.0 };
        return make(d, view, Bar::Bottom, span(top, h - 98.0 + less), span(top, h - 58.0 + less)).status(top);
    }
    let (head, foot, small) = if browser == Browser::Chrome { (54.0, if home { 68.0 } else { 49.0 }, 32.0) } else { (54.0, 44.0 + d.low, 22.0) };
    make(d, view, Bar::Both, span(top + head, h - foot), span(top + small, h)).status(top).bars(head, foot, small)
}

fn android_tablet(d: &Device, view: View) -> Layout {
    let (h, top, head) = (if view.turned { d.w } else { d.h }, if view.turned && d.fold { 24.0 } else { d.top }, 98.0);
    make(d, view, Bar::Top, span(top + head, h - d.low), span(top, h - d.low)).status(top).strip(head, d.low)
}

fn android_phone(d: &Device, view: View) -> Layout {
    let (w, h) = if view.turned { (d.h, d.w) } else { (d.w, d.h) };
    let (top, head) = (if view.turned { 24.0 } else { d.top }, 56.0);
    // Turned on its side, the camera takes a strip of the page's width. Pages run under the lenses of a closed flip phone.
    let side = if view.turned && !matches!(d.cut, Some(Cut::Lenses { .. })) { d.top } else { 0.0 };
    let mut a = make(d, view, Bar::Top, span(top + head, h - d.low), span(top, h)).across(side, w - side).status(top).strip(head, d.low);
    a.max = Sides { bottom: d.low, ..NONE };
    a.safe = if view.cover && view.folded { a.max } else { NONE };
    a
}
