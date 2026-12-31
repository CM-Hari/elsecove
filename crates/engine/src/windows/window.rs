//! A window whose whole area is ours. Its three round buttons are drawn here, because Windows has none that float over a page.
use super::{
    Layer, Main, glass, menu,
    paint::{colour, rect},
    run::{module, soon},
    scene::{Node, What, show_now, with_kit},
    web::Web,
};
use crate::common::{Happened, Look, Place};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MOUSE_EVENT_KIND, COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS, ICoreWebView2CompositionController3,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, POINTL, RECT, WPARAM},
        Graphics::{
            Direct2D::{D2D1_ELLIPSE, D2D1_ROUNDED_RECT},
            DirectComposition::IDCompositionTarget,
            Dwm::{
                DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
                DwmSetWindowAttribute,
            },
            Gdi::{
                BeginPaint, ClientToScreen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetMonitorInfoW, HDC, InvalidateRect, MONITOR_DEFAULTTONEAREST,
                MONITORINFO, MonitorFromWindow, PAINTSTRUCT, ScreenToClient,
            },
        },
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop},
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_LBUTTON,
                VK_RBUTTON,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, Ref, Result, implement, w},
};

const CLASS: PCWSTR = w!("EngineWindow");
const CLEAR: PCWSTR = w!("EngineGlass");
/// What is behind the sidebar, where the Mac shows its frosted glass.
const GROUND: [u32; 2] = [0xe9_e9_eb, 0x27_27_2a];
/// The same for the welcome.
const NIGHT: u32 = 0x0a_09_09;
/// Close, minimize and maximize.
const LIGHTS: [u32; 3] = [0xff_5f_57, 0xfe_bc_2e, 0x28_c8_40];
const LIGHT: f64 = 14.;
const STEP: f64 = 23.;
/// How wide the edge is that one can pull at.
const EDGE: f64 = 6.;
/// Looks whether the mouse is over a part that takes clicks.
const LOOKING: usize = 1;

thread_local! { static ALL: RefCell<Vec<Rc<Frame>>> = const { RefCell::new(Vec::new()) }; }

pub(super) struct Frame {
    pub main: Main,
    pub win: HWND,
    pub root: Node,
    lights: Node,
    _target: IDCompositionTarget,
    heard: Rc<dyn Fn(Happened)>,
    clear: bool,
    least: (f64, f64),
    scale: Cell<f64>,
    size: Cell<(i32, i32)>,
    /// The parts that take clicks. Without this, all of it.
    reach: RefCell<Option<Vec<Place>>>,
    through: Cell<bool>,
    /// The page that has the keyboard, or gets it when the window is used again.
    focus: RefCell<Weak<Web>>,
    /// What the mouse is over, and what it holds on to while a button is down.
    under: RefCell<Option<Node>>,
    held: RefCell<Option<Node>>,
    hover: Cell<bool>,
    pressed: Cell<Option<usize>>,
    active: Cell<bool>,
    /// Black behind everything.
    night: Cell<bool>,
    /// How it was before it filled the screen.
    before: Cell<Option<(WINDOWPLACEMENT, WINDOW_STYLE)>>,
}

pub(super) fn classes() {
    unsafe {
        let icon = LoadIconW(Some(module()), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
        for name in [CLASS, CLEAR] {
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(hears),
                hInstance: module(),
                hIcon: icon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            });
        }
    }
}

fn all() -> Vec<Rc<Frame>> {
    ALL.with_borrow(Clone::clone)
}

pub(super) fn of(win: HWND) -> Option<Rc<Frame>> {
    ALL.with_borrow(|all| all.iter().find(|f| f.win == win).cloned())
}

/// Light or dark is another one now.
pub(super) fn repaint_all() {
    for f in all() {
        f.dress();
    }
}

/// The window the person is using, or the first one that can be seen.
pub(super) fn front() -> Option<Rc<Frame>> {
    let there: Vec<_> = all().into_iter().filter(|f| f.visible()).collect();
    there.iter().find(|f| f.active.get()).or(there.first()).cloned()
}

pub(super) fn any_active() -> bool {
    all().iter().any(|f| f.active.get())
}

unsafe extern "system" fn hears(win: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match of(win).and_then(|f| f.hears(what, w, l)) {
        Some(answer) => LRESULT(answer),
        None => unsafe { DefWindowProcW(win, what, w, l) },
    }
}

fn low(v: isize) -> i32 {
    i32::from(v as u16 as i16)
}

fn high(v: isize) -> i32 {
    i32::from((v >> 16) as u16 as i16)
}

impl Frame {
    fn tell(&self, what: Happened) {
        let heard = self.heard.clone();
        soon(self.main, move |_| heard(what));
    }

    pub fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.win).as_bool() && !IsIconic(self.win).as_bool() }
    }

    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    /// Everything gets its place again.
    pub fn fit(&self) {
        let (w, h) = self.size.get();
        self.root.fit(Place { x: 0., y: 0., width: w.into(), height: h.into() }, (0., 0.), self.scale.get());
    }

    fn dress(&self) {
        let dark = i32::from(super::phone::dark(self.main));
        let round = if self.clear { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
        unsafe {
            let _ = DwmSetWindowAttribute(self.win, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
            let _ = DwmSetWindowAttribute(self.win, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
            let _ = InvalidateRect(Some(self.win), None, true);
        }
    }

    /// A page took the keyboard, or gave it back.
    pub fn focused(&self, web: &Rc<Web>) {
        self.focus.replace(Rc::downgrade(web));
    }

    pub fn has_keyboard(&self) -> Option<Rc<Web>> {
        self.focus.borrow().upgrade()
    }

    /// The window itself takes the keyboard, and no page has it.
    pub fn alone(&self) {
        self.focus.replace(Weak::new());
        if self.active.get() {
            let _ = unsafe { SetFocus(Some(self.win)) };
        }
    }

    /// This page gets the keyboard, unless another one has it by now.
    pub fn back_to(&self, web: &Rc<Web>) {
        if self.has_keyboard().is_none() {
            self.focused(web);
            if self.active.get() {
                web.focus();
            }
        }
    }

    fn ground(&self, pen: HDC) {
        let c = if self.night.get() { NIGHT } else { GROUND[usize::from(super::phone::dark(self.main))] };
        unsafe {
            let brush = CreateSolidBrush(COLORREF((c >> 16) | (c & 0xff00) | ((c & 255) << 16)));
            let mut area = RECT::default();
            let _ = GetClientRect(self.win, &mut area);
            FillRect(pen, &area, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    /// Which edge is there, so that one can pull at it.
    fn edge(&self, x: i32, y: i32) -> u32 {
        let zoomed = unsafe { IsZoomed(self.win).as_bool() };
        if self.clear || zoomed || self.before.get().is_some() {
            return HTCLIENT;
        }
        let ((w, h), e) = (self.size.get(), (EDGE * self.scale.get()).round() as i32);
        match (x < e, x >= w - e, y < e, y >= h - e) {
            (true, _, true, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTLEFT,
            (_, true, ..) => HTRIGHT,
            (_, _, true, _) => HTTOP,
            (_, _, _, true) => HTBOTTOM,
            _ => HTCLIENT,
        }
    }

    fn hears(self: &Rc<Self>, what: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let (win, k) = (self.win, self.scale.get());
        unsafe {
            match what {
                WM_NCCALCSIZE if w.0 != 0 => {
                    // All of it is ours. A maximized window is larger than the screen by its frame, and that part is taken away.
                    if IsZoomed(win).as_bool() && self.before.get().is_none() {
                        let area = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                        let dpi = GetDpiForWindow(win);
                        let part = |m| GetSystemMetricsForDpi(m, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                        let (x, y) = (part(SM_CXSIZEFRAME), part(SM_CYSIZEFRAME));
                        (area.left, area.right, area.top, area.bottom) = (area.left + x, area.right - x, area.top + y, area.bottom - y);
                    }
                    Some(0)
                }
                WM_NCHITTEST => {
                    let mut p = POINT { x: low(l.0), y: high(l.0) };
                    let _ = ScreenToClient(win, &mut p);
                    Some(self.edge(p.x, p.y) as isize)
                }
                WM_NCACTIVATE => {
                    // Without this the system draws an old title bar for a moment.
                    Some(DefWindowProcW(win, what, w, LPARAM(-1)).0)
                }
                WM_ERASEBKGND => {
                    if !self.clear {
                        self.ground(HDC(w.0 as _));
                    }
                    Some(1)
                }
                WM_PAINT => {
                    // The compositor draws. But a window that only says that it is valid is asked again and again, and then no timer has its turn.
                    let mut how = PAINTSTRUCT::default();
                    BeginPaint(win, &mut how);
                    let _ = EndPaint(win, &how);
                    Some(0)
                }
                WM_GETMINMAXINFO => {
                    let info = &mut *(l.0 as *mut MINMAXINFO);
                    if !self.clear {
                        info.ptMinTrackSize = POINT { x: (self.least.0 * k).round() as i32, y: (self.least.1 * k).round() as i32 };
                    }
                    Some(0)
                }
                WM_SIZE => {
                    if w.0 as u32 == SIZE_MINIMIZED {
                        return Some(0);
                    }
                    let size = (low(l.0) & 0xffff, high(l.0) & 0xffff);
                    if self.size.replace(size) != size {
                        self.fit();
                        // While the edge is pulled, page and window have to change together.
                        show_now();
                        self.tell(Happened::Resized);
                    }
                    Some(0)
                }
                WM_MOVE => {
                    self.root.kids().iter().for_each(moved);
                    self.tell(Happened::Moved);
                    Some(0)
                }
                WM_DPICHANGED => {
                    self.scale.set(f64::from((w.0 & 0xffff) as u32) / 96.);
                    let to = *(l.0 as *const RECT);
                    let _ = SetWindowPos(win, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    self.fit();
                    self.tell(Happened::Resized);
                    Some(0)
                }
                WM_ACTIVATE => {
                    let on = w.0 & 0xffff != 0;
                    if self.active.replace(on) != on {
                        self.draw_lights();
                        self.tell(if on { Happened::Focused } else { Happened::Blurred });
                    }
                    None
                }
                WM_SETFOCUS => {
                    if let Some(web) = self.has_keyboard() {
                        soon(self.main, move |_| web.focus());
                    }
                    Some(0)
                }
                // The app is told and ends itself, because something may have to be asked first.
                WM_CLOSE => {
                    self.tell(Happened::Closed);
                    Some(0)
                }
                // Alt alone would open a menu that is not there, and the next key would be lost.
                WM_SYSCOMMAND if w.0 as u32 & 0xfff0 == SC_KEYMENU => Some(0),
                WM_KEYDOWN if w.0 as u32 == u32::from(VK_ESCAPE.0) && glass::escape(self) => Some(0),
                WM_KEYDOWN | WM_SYSKEYDOWN => menu::pressed(self, w.0 as u32, None).then_some(0),
                WM_TIMER if w.0 == LOOKING => {
                    self.look();
                    Some(0)
                }
                WM_SETCURSOR if low(l.0) as u32 == HTCLIENT => {
                    self.point();
                    Some(1)
                }
                WM_MOUSEMOVE..=WM_MBUTTONDBLCLK | WM_XBUTTONDOWN..=WM_XBUTTONDBLCLK => {
                    self.mouse(what, w.0, low(l.0), high(l.0));
                    Some(isize::from((WM_XBUTTONDOWN..=WM_XBUTTONDBLCLK).contains(&what)))
                }
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    let mut p = POINT { x: low(l.0), y: high(l.0) };
                    let _ = ScreenToClient(win, &mut p);
                    self.mouse(what, w.0, p.x, p.y);
                    Some(0)
                }
                WM_MOUSELEAVE => {
                    self.over(None);
                    Some(0)
                }
                WM_CAPTURECHANGED => {
                    self.held.take();
                    Some(0)
                }
                _ => None,
            }
        }
    }

    /// Shows the pointer that belongs to what is under it.
    pub fn point(&self) {
        let cursor = match &*self.under.borrow() {
            Some(n) if n.pane().is_some() => unsafe { LoadCursorW(None, IDC_CROSS) }.ok(),
            Some(n) => n.web().and_then(|w| w.cursor()),
            None => None,
        };
        unsafe { SetCursor(cursor.or_else(|| LoadCursorW(None, IDC_ARROW).ok())) };
    }

    /// The mouse is over this now, and over nothing else.
    fn over(&self, now: Option<Node>) {
        let was = self.under.replace(now.clone());
        if was == now {
            return;
        }
        if let Some(was) = was {
            if let Some(web) = was.web() {
                web.mouse(COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(0), 0, POINT::default());
            } else if let Some(pane) = was.pane() {
                pane.left();
            }
        }
        let on = now.as_ref().is_some_and(Node::is_lights);
        if self.hover.replace(on) != on {
            self.draw_lights();
        }
        self.point();
    }

    /// What happens to the mouse in this window, in pixels.
    pub fn mouse(self: &Rc<Self>, what: u32, w: usize, px: i32, py: i32) {
        let k = self.scale.get();
        let (x, y) = (f64::from(px) / k, f64::from(py) / k);
        let down = matches!(
            what,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_XBUTTONDBLCLK
        );
        let up = matches!(what, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP);
        let held = self.held.borrow().clone();
        let node = match held {
            Some(held) => Some(held),
            None => {
                let hit = self.root.hit(x, y).map(|h| h.0);
                self.over(hit.clone());
                hit
            }
        };
        if what == WM_MOUSEMOVE {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.win, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut track) };
        }
        let Some(node) = node else { return };
        if down && self.held.borrow().is_none() {
            self.held.replace(Some(node.clone()));
            unsafe { SetCapture(self.win) };
        }
        let at = node.0.now.get().0;
        let (ix, iy) = (x - at.x / k, y - at.y / k);
        if let Some(web) = node.web() {
            if down {
                web.touch();
                if web.types() {
                    web.focus();
                }
            }
            let data =
                if matches!(what, WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK) { high(w as isize) as u32 } else { 0 };
            let spot = POINT { x: px - at.x as i32, y: py - at.y as i32 };
            web.mouse(COREWEBVIEW2_MOUSE_EVENT_KIND(what as i32), COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS((w & 0xffff) as i32), data, spot);
        } else if let Some(pane) = node.pane() {
            pane.mouse(what, high(w as isize), ix, iy);
        } else if node.is_lights() {
            self.light(what, ix);
        }
        // The last button is up again.
        if up && w & 0x73 == 0 {
            self.held.take();
            unsafe {
                if GetCapture() == self.win {
                    let _ = ReleaseCapture();
                }
            }
        }
    }

    fn light(self: &Rc<Self>, what: u32, x: f64) {
        let on = (0..3).find(|i| x >= *i as f64 * STEP && x < *i as f64 * STEP + LIGHT);
        match what {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.pressed.set(on),
            WM_LBUTTONUP => {
                if let Some(n) = self.pressed.take().filter(|n| on == Some(*n)) {
                    let me = self.clone();
                    soon(self.main, move |_| me.act(n));
                }
            }
            _ => return,
        }
        self.draw_lights();
    }

    fn act(&self, n: usize) {
        match n {
            0 => self.tell(Happened::Closed),
            1 => self.minimize(),
            _ => self.swell(),
        }
    }

    pub fn minimize(&self) {
        let _ = unsafe { ShowWindow(self.win, SW_MINIMIZE) };
    }

    /// Fills the screen's free area, or gets its own size back.
    pub fn swell(&self) {
        unsafe {
            let _ = ShowWindow(self.win, if IsZoomed(self.win).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
        }
    }

    pub fn is_full(&self) -> bool {
        self.before.get().is_some()
    }

    /// Fills the whole screen, or gets its place back.
    pub fn fill(&self, yes: bool) {
        if self.clear || yes == self.is_full() {
            return;
        }
        let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
        unsafe {
            if yes {
                let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.win, &mut place);
                let style = WINDOW_STYLE(GetWindowLongPtrW(self.win, GWL_STYLE) as u32);
                self.before.set(Some((place, style)));
                let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.win, MONITOR_DEFAULTTONEAREST), &mut screen);
                SetWindowLongPtrW(self.win, GWL_STYLE, (style & !(WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE)).0 as isize);
                let r = screen.rcMonitor;
                let _ = SetWindowPos(self.win, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
            } else if let Some((place, style)) = self.before.take() {
                SetWindowLongPtrW(self.win, GWL_STYLE, style.0 as isize);
                let _ = SetWindowPlacement(self.win, &place);
                let _ = SetWindowPos(self.win, None, 0, 0, 0, 0, flags | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        self.tell(Happened::Full(yes));
    }

    pub fn draw_lights(&self) {
        let (p, k) = self.lights.0.now.get();
        if p.width < 1. {
            return;
        }
        let (hover, pressed, active) = (self.hover.get(), self.pressed.get(), self.active.get());
        let made = with_kit(|kit| {
            kit.surface(p.width as u32, p.height as u32, |pen, (left, top)| unsafe {
                let (k, r) = (k as f32, (LIGHT / 2. * k) as f32);
                for (i, rgb) in LIGHTS.into_iter().enumerate() {
                    let centre = windows_numerics::Vector2 { X: left + i as f32 * STEP as f32 * k + r, Y: top + r };
                    let fill = if active || hover { colour(pen, rgb, 1.)? } else { colour(pen, 0x80_80_80, 0.45)? };
                    let round = D2D1_ELLIPSE { point: centre, radiusX: r, radiusY: r };
                    pen.FillEllipse(&round, &fill);
                    if pressed == Some(i) {
                        pen.FillEllipse(&round, &colour(pen, 0, 0.2)?);
                    }
                    if hover {
                        let (sign, a) = (colour(pen, 0, 0.55)?, 2.8 * k);
                        let line = |dx: f32, dy: f32, ex: f32, ey: f32| {
                            let at = |x: f32, y: f32| windows_numerics::Vector2 { X: centre.X + x, Y: centre.Y + y };
                            pen.DrawLine(at(dx, dy), at(ex, ey), &sign, 1.3 * k, None);
                        };
                        match i {
                            0 => {
                                line(-a * 0.85, -a * 0.85, a * 0.85, a * 0.85);
                                line(a * 0.85, -a * 0.85, -a * 0.85, a * 0.85);
                            }
                            1 => line(-a, 0., a, 0.),
                            _ => pen.DrawRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: rect(Place {
                                        x: f64::from(centre.X - a * 0.85),
                                        y: f64::from(centre.Y - a * 0.85),
                                        width: f64::from(a * 1.7),
                                        height: f64::from(a * 1.7),
                                    }),
                                    radiusX: 0.8 * k,
                                    radiusY: 0.8 * k,
                                },
                                &sign,
                                1.2 * k,
                                None,
                            ),
                        }
                    }
                }
                Ok(())
            })
        });
        self.lights.draw(made.as_ref());
    }

    /// Lets the mouse through where nothing takes it. The system asks only once per window, so this looks again and again while such a window can be seen.
    fn look(&self) {
        let reach = self.reach.borrow();
        let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 };
        let through = reach.as_ref().is_some_and(|parts| {
            let (x, y) = self.pointer();
            !parts.iter().any(|p| x >= p.x && y >= p.y && x < p.x + p.width && y < p.y + p.height)
        });
        if through != self.through.get() && !(held && self.held.borrow().is_some()) {
            self.through.set(through);
            unsafe {
                let had = GetWindowLongPtrW(self.win, GWL_EXSTYLE);
                let bit = WS_EX_TRANSPARENT.0 as isize;
                SetWindowLongPtrW(self.win, GWL_EXSTYLE, if through { had | bit } else { had & !bit });
            }
        }
    }

    /// Where the mouse is in this window, in points.
    pub fn pointer(&self) -> (f64, f64) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.win, &mut p);
        }
        (f64::from(p.x) / self.scale.get(), f64::from(p.y) / self.scale.get())
    }

    /// A place in the window, on the screen and in pixels.
    pub fn on_screen(&self, x: f64, y: f64) -> POINT {
        let k = self.scale.get();
        let mut p = POINT { x: (x * k).round() as i32, y: (y * k).round() as i32 };
        let _ = unsafe { ClientToScreen(self.win, &mut p) };
        p
    }
}

fn moved(node: &Node) {
    if let Some(web) = node.web() {
        web.moved();
    }
    node.kids().iter().for_each(moved);
}

/// Files and texts that are dragged from other programs onto a page.
#[implement(IDropTarget)]
struct Drops {
    win: HWND,
    on: RefCell<Option<Node>>,
    what: RefCell<Option<IDataObject>>,
}

impl Drops_Impl {
    fn page(&self, at: &POINTL) -> Option<(Node, POINT)> {
        let frame = of(self.win)?;
        let mut p = POINT { x: at.x, y: at.y };
        let _ = unsafe { ScreenToClient(self.win, &mut p) };
        let k = frame.scale.get();
        let node = frame.root.hit(f64::from(p.x) / k, f64::from(p.y) / k)?.0;
        node.web()?;
        let from = node.0.now.get().0;
        Some((node, POINT { x: p.x - from.x as i32, y: p.y - from.y as i32 }))
    }

    fn way(node: &Node) -> Option<ICoreWebView2CompositionController3> {
        node.web()?.drops()
    }

    fn go(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let now = self.page(at);
        let was = self.on.borrow().clone();
        let node = now.as_ref().map(|n| n.0.clone());
        unsafe {
            let allowed = *effect;
            *effect = DROPEFFECT_NONE;
            let entered = was != node;
            if entered && let Some(way) = was.as_ref().and_then(Self::way) {
                let _ = way.DragLeave();
            }
            self.on.replace(node);
            if let Some((node, spot)) = now
                && let Some(way) = Self::way(&node)
            {
                let mut answer = allowed.0;
                if entered {
                    way.DragEnter(self.what.borrow().as_ref(), keys.0, spot, &mut answer)?;
                } else {
                    way.DragOver(keys.0, spot, &mut answer)?;
                }
                *effect = DROPEFFECT(answer);
            }
        }
        Ok(())
    }
}

impl IDropTarget_Impl for Drops_Impl {
    fn DragEnter(&self, what: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.what.replace(what.cloned());
        self.on.take();
        self.go(keys, at, effect)
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.go(keys, at, effect)
    }

    fn DragLeave(&self) -> Result<()> {
        self.what.take();
        if let Some(way) = self.on.take().as_ref().and_then(Self::way) {
            unsafe { way.DragLeave()? };
        }
        Ok(())
    }

    fn Drop(&self, what: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.go(keys, at, effect)?;
        self.what.take();
        self.on.take();
        if let Some((node, spot)) = self.page(at)
            && let Some(way) = Self::way(&node)
        {
            unsafe {
                let mut answer = (*effect).0;
                way.Drop(what.as_ref(), keys.0, spot, &mut answer)?;
                *effect = DROPEFFECT(answer);
            }
        }
        Ok(())
    }
}

pub struct Window(pub(super) Rc<Frame>);

impl Window {
    pub fn new(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        Self::made(main, look, heard, false)
    }

    /// A window of which only what is drawn in it can be seen.
    pub fn glass(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        Self::made(main, look, heard, true)
    }

    fn made(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>, clear: bool) -> Self {
        unsafe {
            let (class, style, extra) = if clear {
                (CLEAR, WS_POPUP, WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TOOLWINDOW)
            } else {
                (CLASS, WS_OVERLAPPEDWINDOW, WS_EX_APPWINDOW)
            };
            let made =
                CreateWindowExW(extra, class, &HSTRING::from(look.title), style, CW_USEDEFAULT, CW_USEDEFAULT, 400, 300, None, None, Some(module()), None);
            let win = made.expect("a window");
            let (root, lights) = (Node::new(What::Group).expect("something to draw on"), Node::new(What::Lights).expect("something to draw on"));
            let k = f64::from(GetDpiForWindow(win)) / 96.;
            let frame = Rc::new(Frame {
                main,
                win,
                _target: root.lowest(win).expect("something to draw on"),
                root: root.clone(),
                lights: lights.clone(),
                heard,
                clear,
                least: look.least,
                scale: Cell::new(k),
                size: Cell::new((0, 0)),
                reach: RefCell::default(),
                through: Cell::new(false),
                focus: RefCell::default(),
                under: RefCell::default(),
                held: RefCell::default(),
                hover: Cell::new(false),
                pressed: Cell::new(None),
                active: Cell::new(false),
                night: Cell::default(),
                before: Cell::new(None),
            });
            root.belongs(&frame);
            ALL.with_borrow_mut(|all| all.push(frame.clone()));
            root.add(&lights);
            if clear {
                let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA);
            } else {
                // The system draws its shadow only around a window that has a frame, so one that nobody sees stays.
                let _ = DwmExtendFrameIntoClientArea(win, &MARGINS { cyTopHeight: 1, ..Default::default() });
            }
            frame.dress();
            let target: IDropTarget = Drops { win, on: RefCell::default(), what: RefCell::default() }.into();
            let _ = RegisterDragDrop(win, &target);
            let (w, h) = ((look.width * k).round() as i32, (look.height * k).round() as i32);
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST), &mut screen);
            let (r, flags) = (screen.rcWork, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            let (w, h) = if clear { (w, h) } else { (w.min(r.right - r.left), h.min(r.bottom - r.top)) };
            let _ = SetWindowPos(win, None, r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2, w, h, flags);
            let window = Self(frame);
            window.lights(look.buttons);
            window
        }
    }

    /// Only the Mac moves its buttons by itself.
    pub fn settle(&self) {}

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.0.win, if IsIconic(self.0.win).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.0.win);
        }
        self.0.awaken();
    }

    /// You are working in it.
    pub fn active(&self) -> bool {
        self.0.active.get()
    }

    /// It can be seen, as far as this app knows.
    pub fn visible(&self) -> bool {
        self.0.visible()
    }

    pub fn size(&self) -> (f64, f64) {
        let ((w, h), k) = (self.0.size.get(), self.0.scale.get());
        (f64::from(w) / k, f64::from(h) / k)
    }

    pub fn set_title(&self, text: &str) {
        let _ = unsafe { SetWindowTextW(self.0.win, &HSTRING::from(text)) };
    }

    /// Black behind everything, while the welcome lies over it.
    pub fn night(&self, yes: bool) {
        self.0.night.set(yes);
        let _ = unsafe { InvalidateRect(Some(self.0.win), None, true) };
    }

    pub fn show_buttons(&self, yes: bool) {
        self.0.lights.hide(!yes);
    }

    /// Gives a view the keyboard.
    pub fn focus(&self, view: &dyn Layer) {
        if let Some(web) = view.inner() {
            self.0.focused(&web);
            if self.0.active.get() {
                web.focus();
            }
        }
    }

    /// Lets the person move the window with the mouse button that is down now.
    pub fn drag(&self, _: Main) {
        let win = self.0.win;
        unsafe {
            let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            // It may be up again already, and then the window would stick to the mouse.
            if GetAsyncKeyState(button.0.into()) >= 0 {
                return;
            }
            self.0.held.take();
            let _ = ReleaseCapture();
            self.0.over(None);
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let at = LPARAM(((p.y as isize & 0xffff) << 16) | (p.x as isize & 0xffff));
            // Moving has a loop of its own, which must not run inside the app's turn: nothing else would get through until it ends.
            let _ = PostMessageW(Some(win), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), at);
        }
    }

    /// For tests: there, without asking for the keyboard.
    pub fn show_aside(&self) {
        let _ = unsafe { ShowWindow(self.0.win, SW_SHOWNOACTIVATE) };
        self.0.awaken();
    }

    /// For tests: a click on the red button.
    #[cfg(debug_assertions)]
    pub fn press_close(&self) {
        self.0.act(0);
    }

    /// For tests: the sizes of all windows of this app that are on the screen, whoever still knows them.
    #[cfg(debug_assertions)]
    pub fn on_screen(_: Main) -> Vec<(f64, f64)> {
        unsafe extern "system" fn each(win: HWND, to: LPARAM) -> windows::core::BOOL {
            unsafe {
                let mut name = [0u16; 32];
                let n = GetClassNameW(win, &mut name) as usize;
                if IsWindowVisible(win).as_bool() && String::from_utf16_lossy(&name[..n]).starts_with("Engine") {
                    let (mut r, k) = (RECT::default(), f64::from(GetDpiForWindow(win)) / 96.);
                    let _ = GetClientRect(win, &mut r);
                    (*(to.0 as *mut Vec<(f64, f64)>)).push((f64::from(r.right) / k, f64::from(r.bottom) / k));
                }
            }
            true.into()
        }
        let mut found = Vec::new();
        unsafe {
            let _ = EnumThreadWindows(windows::Win32::System::Threading::GetCurrentThreadId(), Some(each), LPARAM(&raw mut found as isize));
        }
        found
    }

    /// What a double click on a title bar does.
    pub fn zoom(&self) {
        self.0.swell();
    }

    /// Puts a view on top of the others, or brings it back to the top.
    pub fn add(&self, view: &dyn Layer) {
        self.0.root.add(view.outer());
        self.0.root.add(&self.0.lights);
        view.placed();
    }

    pub fn place(&self, view: &dyn Layer, at: Place) {
        view.outer().place(Some(at));
        view.placed();
    }

    /// For tests: the mouse goes there, and may press its button. It is given to the page that a real one would reach.
    pub fn mouse(&self, x: f64, y: f64, press: bool) {
        let k = self.0.scale.get();
        let (x, y) = ((x * k).round() as i32, (y * k).round() as i32);
        self.0.mouse(WM_MOUSEMOVE, 0, x, y);
        if press {
            self.0.mouse(WM_LBUTTONDOWN, 1, x, y);
            self.0.mouse(WM_LBUTTONUP, 0, x, y);
        }
    }

    pub fn bounds(&self, _: Main) -> Place {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.0.win, &mut r) };
        super::phone::to_points(r)
    }

    /// Gives it a place on the screens and a size.
    pub fn put(&self, _: Main, to: Place, _: bool) {
        let r = super::phone::to_pixels(to);
        let _ = unsafe { SetWindowPos(self.0.win, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// Moves the window's own buttons.
    pub fn lights(&self, at: (f64, f64)) {
        self.0.lights.place(Some(Place { x: at.0, y: at.1, width: 60., height: LIGHT }));
    }

    /// Hands every click to whatever is behind it.
    pub fn through(&self, yes: bool) {
        self.reach(yes.then(Vec::new));
    }

    /// Takes clicks only in these places, and hands all others to whatever is behind it.
    pub fn reach(&self, parts: Option<Vec<Place>>) {
        let some = parts.is_some();
        self.0.reach.replace(parts);
        unsafe {
            if some {
                SetTimer(Some(self.0.win), LOOKING, 30, None);
            } else {
                let _ = KillTimer(Some(self.0.win), LOOKING);
            }
        }
        self.0.look();
    }

    /// Shows it above the window you use, which keeps the keyboard.
    pub fn appear(&self) {
        if let Some(over) = front().filter(|f| f.win != self.0.win) {
            self.own(Some(over.win));
        }
        let _ = unsafe { ShowWindow(self.0.win, SW_SHOWNOACTIVATE) };
        self.0.awaken();
    }

    fn own(&self, over: Option<HWND>) {
        unsafe { SetWindowLongPtrW(self.0.win, GWLP_HWNDPARENT, over.map_or(0, |w| w.0 as isize)) };
    }

    /// Floats above the app's other windows, or is one like any other. Above other apps it never is here, so nothing changes while you are in one.
    pub fn float(&self, yes: bool, over: &Window) {
        if yes || over.0.active.get() {
            self.own(yes.then_some(over.0.win));
        }
    }

    /// For tests: a mouse button goes down (0), moves (1) or comes up (2) here.
    #[cfg(debug_assertions)]
    pub fn finger(&self, x: f64, y: f64, what: u8) {
        let k = self.0.scale.get();
        let (what, keys) = [(WM_LBUTTONDOWN, 1), (WM_MOUSEMOVE, 1), (WM_LBUTTONUP, 0)][usize::from(what.min(2))];
        self.0.mouse(what, keys, (x * k).round() as i32, (y * k).round() as i32);
    }

    pub fn is_front(&self) -> bool {
        self.0.active.get()
    }
}

impl Frame {
    /// Pages in a window that can be seen again go on.
    fn awaken(&self) {
        fn each(n: &Node) {
            if let Some(web) = n.web() {
                web.rest();
            }
            n.kids().iter().for_each(each);
        }
        each(&self.root);
        self.fit();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let win = self.0.win;
        // The pages in it live on in the hidden window until they are dropped themselves.
        for kid in self.0.root.kids() {
            self.0.root.remove(&kid);
            kid.kids().iter().chain([&kid]).filter_map(Node::web).for_each(|w| w.settle(None));
        }
        ALL.with_borrow_mut(|all| all.retain(|f| f.win != win));
        unsafe {
            let _ = RevokeDragDrop(win);
            let _ = DestroyWindow(win);
        }
    }
}
