//! What a drawn phone needs: a drawing with a hole in it, and behind the hole a page that believes it is on a phone. Its see-through window is in `window.rs`.
use super::{
    Layer, Main, Shot, View,
    page::{BESIDE, Hear, Recipe},
    paint::Bitmap,
    scene::{Node, What},
    shot,
    web::Web,
    window,
};
use crate::common::{Display, Dress, Own, Place, Said, Site};
use std::{cell::RefCell, rc::Rc};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
use windows::{
    Win32::{
        Foundation::{LPARAM, POINT, RECT},
        Graphics::Gdi::{CreateDCW, DeleteDC, EnumDisplayMonitors, GetDeviceCaps, GetMonitorInfoW, HDC, HMONITOR, HORZSIZE, MONITORINFO, MONITORINFOEXW},
        System::{
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            SystemInformation::GetLocalTime,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::GetCursorPos,
        },
    },
    core::{BOOL, Interface, PCWSTR, w},
};

/// A screen, in pixels, and how many of them make a point there.
struct Screen {
    all: RECT,
    free: RECT,
    k: f64,
    /// How wide it is, in millimetres.
    wide: f64,
}

impl Screen {
    /// Each screen has points of its own size. They count from the place where the screen begins, so that no two screens have the same ones.
    fn points(&self, r: RECT) -> Place {
        let on = |v: i32, from: i32| f64::from(from) + f64::from(v - from) / self.k;
        let (x, y) = (on(r.left, self.all.left), on(r.top, self.all.top));
        Place { x, y, width: f64::from(r.right - r.left) / self.k, height: f64::from(r.bottom - r.top) / self.k }
    }

    fn pixels(&self, p: Place) -> RECT {
        let on = |v: f64, from: i32| (f64::from(from) + (v - f64::from(from)) * self.k).round() as i32;
        let (left, top) = (on(p.x, self.all.left), on(p.y, self.all.top));
        RECT { left, top, right: left + (p.width * self.k).round() as i32, bottom: top + (p.height * self.k).round() as i32 }
    }
}

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(one: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(one, (&raw mut info).cast::<MONITORINFO>()).as_bool() {
                let (mut x, mut y) = (96, 96);
                let _ = GetDpiForMonitor(one, MDT_EFFECTIVE_DPI, &mut x, &mut y);
                let name = PCWSTR(info.szDevice.as_ptr());
                let pen = CreateDCW(name, name, PCWSTR::null(), None);
                let wide = f64::from(GetDeviceCaps(Some(pen), HORZSIZE));
                let _ = DeleteDC(pen);
                let all = &mut *(to.0 as *mut Vec<Screen>);
                all.push(Screen { all: info.monitorInfo.rcMonitor, free: info.monitorInfo.rcWork, k: f64::from(x) / 96., wide });
            }
        }
        true.into()
    }
    let mut all: Vec<Screen> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut all as isize)) };
    all
}

/// The screen whose area is nearest to this place, if both are measured alike.
fn nearest(all: &[Screen], x: f64, y: f64, area: impl Fn(&Screen) -> Place) -> Option<&Screen> {
    let far = |s: &Screen| {
        let a = area(s);
        let (dx, dy) = ((a.x - x).max(x - a.x - a.width).max(0.), (a.y - y).max(y - a.y - a.height).max(0.));
        dx * dx + dy * dy
    };
    all.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
}

pub(super) fn to_points(r: RECT) -> Place {
    let all = screens();
    let (x, y) = (f64::from(r.left + r.right) / 2., f64::from(r.top + r.bottom) / 2.);
    let area =
        |s: &Screen| Place { x: s.all.left.into(), y: s.all.top.into(), width: (s.all.right - s.all.left).into(), height: (s.all.bottom - s.all.top).into() };
    nearest(&all, x, y, area).map(|s| s.points(r)).unwrap_or_default()
}

pub(super) fn to_pixels(p: Place) -> RECT {
    let all = screens();
    nearest(&all, p.x + p.width / 2., p.y + p.height / 2., |s| s.points(s.all)).map(|s| s.pixels(p)).unwrap_or_default()
}

pub fn displays(_: Main) -> Vec<Display> {
    let one = |(i, s): (usize, &Screen)| Display {
        id: i as u32,
        area: s.points(s.free),
        per: (80. ..3000.).contains(&s.wide).then(|| f64::from(s.all.right - s.all.left) / s.k / s.wide),
    };
    screens().iter().enumerate().map(one).collect()
}

/// Where the mouse is.
pub fn mouse(_: Main) -> (f64, f64) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let at = to_points(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y });
    (at.x, at.y)
}

/// The app is the one being used now.
pub fn active(_: Main) -> bool {
    window::any_active()
}

/// The time as it stands in the name of a picture: 2026-01-31 at 09.41.00.
pub fn stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} at {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn dark(_: Main) -> bool {
    let (mut light, mut size) = (1u32, 4);
    let from = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, from, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut size)) };
    got.is_ok() && light == 0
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
        view.web.set_types(false);
        let gap: Rc<RefCell<Gap>> = Rc::default();
        let inside = gap.clone();
        view.web.takes_only(move |x, y| !inside.borrow().shows_page(x, y));
        Self { view, gap }
    }

    /// Where the page shows through, and what lies over it there.
    pub fn open(&self, hole: Option<Place>, covers: Vec<Place>) {
        self.gap.replace(Gap { hole, covers });
    }

    /// Whether the drawing may have the keyboard now, for an address typed on the phone.
    pub fn types(&self, yes: bool) {
        self.view.web.set_types(yes);
    }
}

impl Layer for Drawing {
    fn outer(&self) -> &Node {
        self.view.outer()
    }

    fn inner(&self) -> Option<Rc<Web>> {
        self.view.inner()
    }
}

impl View {
    /// The page in a phone. `heard` gets what the scripts beside it post to `app`.
    pub fn phone(main: Main, site: &Site, heard: Rc<dyn Fn(String)>, said: Rc<dyn Fn(Said)>) -> Self {
        let said: Hear = said;
        Self::site(main, site, Recipe::of(site).phone(heard), said)
    }

    pub fn dress(&self, _: Main, d: &Dress) {
        self.web.ground(if d.dark { (18, 255) } else { (255, 255) });
        self.rescript(d.agent, d.dark, d.open, d.beside, d.teller);
    }

    /// Runs a script beside the page and gives what it answers, if that is a text.
    pub fn beside(&self, _: Main, text: &str, done: impl Fn(Option<String>) + 'static) {
        self.web.eval(Some(BESIDE), text.into(), false, move |got| done(got.ok()));
    }

    /// Shows the page at this size, however wide it believes to be.
    pub fn scale(&self, k: f64) {
        if (self.web.zoomed() - k).abs() > 1e-6 {
            self.web.zoom(k);
        }
    }

    /// The engine takes the screen's own here.
    pub fn ratio(&self, _: f64) {}

    /// The engine has no word for this here.
    pub fn shrinks(&self, _: f64) {}

    /// Lies behind a screen with round corners, of which the page may take only a part. Both places are the window's.
    pub fn sit(&self, screen: Place, radius: f64, page: Place) {
        self.outer.place(Some(screen));
        self.round(radius);
        let at = Place { x: page.x - screen.x, y: page.y - screen.y, ..page };
        // The page, and the pane and the picture that lie over it.
        self.outer.kids().iter().for_each(|k| k.place(Some(at)));
    }

    /// Lays a picture over the page, exactly where it is now, so that it can change its shape unseen. Without one, takes it away.
    pub fn cover(&self, _: Main, with: Option<&Shot>) {
        let old: Vec<_> = self.outer.kids().into_iter().filter(Node::is_picture).collect();
        if let Some(node) = with.and_then(|shot| Node::new(What::Picture(shot.0.clone()))) {
            self.outer.add(&node);
            node.place(self.web.node.place_of());
        }
        old.iter().for_each(|k| self.outer.remove(k));
    }

    /// The page goes on, but cannot be seen. A picture of it can still be taken.
    pub fn fade(&self, yes: bool) {
        self.outer.fade(if yes { 0. } else { 1. });
    }

    pub fn mute(&self, yes: bool) {
        self.web.when(move |_, live| {
            let _ = live.core.cast::<ICoreWebView2_8>().and_then(|c| unsafe { c.SetIsMuted(yes) });
        });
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
        self.texture(part, move |got, part, k| done(got.and_then(|t| shot::part(&t, part, k, wide)).map(Shot)));
    }

    /// A picture in which this part of the page is, which part of it that is, and how many of its pixels go into a point of this view.
    pub(super) fn texture(&self, part: Option<Place>, done: impl FnOnce(Option<Bitmap>, Option<Place>, f64) + 'static) {
        let (w, h) = self.web.node.size();
        let beyond = part.filter(|p| p.x < 0. || p.y < 0. || p.x + p.width > w + 1. || p.y + p.height > h + 1.);
        self.web.picture(beyond, move |got, k| done(got, part.filter(|_| beyond.is_none()), k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_each_screen_by_its_own_points() {
        let screen = |left, top, right, bottom, k| {
            let all = RECT { left, top, right, bottom };
            Screen { all, free: all, k, wide: 0. }
        };
        let all = [screen(0, 0, 3000, 2000, 2.), screen(3000, 0, 4920, 1080, 1.), screen(-2560, 100, 0, 1540, 1.5)];
        for s in &all {
            let r = RECT { left: s.all.left + 300, top: s.all.top + 60, right: s.all.left + 900, bottom: s.all.top + 360 };
            let p = s.points(r);
            assert!((p.width - 600. / s.k).abs() < 1e-9);
            let found = nearest(&all, p.x + p.width / 2., p.y + p.height / 2., |s| s.points(s.all)).unwrap();
            assert_eq!(found.pixels(p), r);
        }
    }

    #[test]
    fn names_a_picture_after_the_time() {
        let s = stamp();
        assert!(s.len() == 22 && s[10..14] == *" at " && s[14..].matches('.').count() == 2, "{s}");
    }
}
