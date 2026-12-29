//! What has a place in the window, and the developer tools. WebView2 opens them only in a window of their own, so that window is taken into ours.
use super::{
    Main, View,
    run::{module, soon, wait},
    scene::{Node, What},
    web::Web,
    window::Frame,
};
use crate::common::Place;
use std::{
    cell::Cell,
    rc::{Rc, Weak},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::{BOOL, PCWSTR, w},
};

/// Something with a place in the window.
pub trait Layer {
    /// All of it.
    #[doc(hidden)]
    fn outer(&self) -> &Node;
    /// Always the same for the same one, wherever the app keeps it.
    fn id(&self) -> usize {
        self.outer().id()
    }

    /// The part that takes the keyboard.
    #[doc(hidden)]
    fn inner(&self) -> Option<Rc<Web>>;

    /// Its place in the window has been set.
    fn placed(&self) {}

    fn hide(&self, yes: bool) {
        self.outer().hide(yes);
    }

    fn round(&self, radius: f64) {
        self.outer().round(radius);
    }
}

/// A window of the engine in one of ours. Ours is around it and cuts off what is not to be seen.
pub(super) struct Guest {
    around: Cell<HWND>,
    win: Cell<Option<HWND>>,
    /// The page whose tools these are.
    web: Rc<Web>,
    at: Cell<Place>,
    me: Weak<Guest>,
}

const HOST: PCWSTR = w!("EngineGuest");

unsafe extern "system" fn hears(win: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // The engine leaves the keyboard where it is when somebody clicks into its window, because this window is not the outermost one here.
        let pressed = what == WM_PARENTNOTIFY && [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_XBUTTONDOWN].contains(&((w.0 & 0xffff) as u32));
        if (pressed || what == WM_SETFOCUS)
            && let Ok(inner) = GetWindow(win, GW_CHILD)
        {
            let _ = SetFocus(Some(inner));
            return LRESULT(0);
        }
        DefWindowProcW(win, what, w, l)
    }
}

pub(super) fn classes() {
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hears), hInstance: module(), lpszClassName: HOST, ..Default::default() });
    }
}

/// The windows of developer tools that this process has open by itself.
fn open(pid: u32) -> Vec<HWND> {
    struct Look(u32, Vec<HWND>);
    unsafe extern "system" fn each(win: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(to.0 as *mut Look);
            let (mut by, mut name, mut title) = (0, [0u16; 32], [0u16; 64]);
            GetWindowThreadProcessId(win, Some(&mut by));
            let n = GetClassNameW(win, &mut name) as usize;
            let t = GetWindowTextW(win, &mut title) as usize;
            if by == look.0
                && IsWindowVisible(win).as_bool()
                && String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1"
                && String::from_utf16_lossy(&title[..t]).starts_with("DevTools")
            {
                look.1.push(win);
            }
        }
        true.into()
    }
    let mut look = Look(pid, Vec::new());
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut look as isize)) };
    look.1
}

/// How much of the window lies beside and above the page in it. The engine draws a title bar of its own there, which has no use in ours.
fn edges(win: HWND) -> (i32, i32) {
    let (mut all, mut page) = (RECT::default(), RECT::default());
    let there = unsafe {
        FindWindowExW(Some(win), None, w!("Chrome_RenderWidgetHostHWND"), None).is_ok_and(|p| GetWindowRect(p, &mut page).is_ok())
            && GetWindowRect(win, &mut all).is_ok()
    };
    let (side, top) = (page.left - all.left, page.top - all.top);
    if there && (0..=40).contains(&side) && (0..=120).contains(&top) { (side, top) } else { (0, 0) }
}

impl Guest {
    /// Takes the window in as soon as it is there.
    fn look(&self) -> bool {
        if self.win.get().is_some() {
            return true;
        }
        let pid = u32::try_from(self.web.world.browser()).unwrap_or(0);
        let Some(win) = open(pid).first().copied().filter(|_| pid != 0) else { return false };
        unsafe {
            let style = WINDOW_STYLE(GetWindowLongPtrW(win, GWL_STYLE) as u32);
            let front = GetForegroundWindow() == win;
            let _ = ShowWindow(win, SW_HIDE);
            SetWindowLongPtrW(
                win,
                GWL_STYLE,
                ((style & !(WS_CAPTION | WS_THICKFRAME | WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) | WS_CHILD).0 as isize,
            );
            let had = GetWindowLongPtrW(win, GWL_EXSTYLE);
            SetWindowLongPtrW(win, GWL_EXSTYLE, (had | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize));
            if SetParent(win, Some(self.around.get())).is_err() {
                // It stays a window of its own then.
                SetWindowLongPtrW(win, GWL_STYLE, style.0 as isize);
                let _ = ShowWindow(win, SW_SHOW);
                return true;
            }
            self.win.set(Some(win));
            if let Some(ours) = self.web.frame().filter(|_| front) {
                let _ = SetForegroundWindow(ours.win);
            }
        }
        self.fit(self.at.get());
        for ms in [150, 600, 2000] {
            // The window finds its final form only after a while.
            let me = self.me.clone();
            wait(self.web.main, Duration::from_millis(ms), move |_| {
                if let Some(me) = me.upgrade() {
                    me.fit(me.at.get());
                }
            });
        }
        true
    }

    /// Its place in the window, in pixels.
    pub fn fit(&self, to: Place) {
        self.at.set(to);
        let (w, h) = (to.width as i32, to.height as i32);
        unsafe {
            let _ = SetWindowPos(self.around.get(), Some(HWND_TOP), to.x as i32, to.y as i32, w, h, SWP_NOACTIVATE);
            if let Some(win) = self.win.get() {
                let (side, top) = edges(win);
                let _ = SetWindowPos(win, None, -side, -top, w + 2 * side, h + top + side, SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
            }
        }
    }

    /// Seen or not, and in which window.
    pub fn rest(&self, frame: Option<&Rc<Frame>>, seen: bool) {
        unsafe {
            if let Some(f) = frame {
                let _ = SetParent(self.around.get(), Some(f.win));
            }
            let _ = ShowWindow(self.around.get(), if seen && frame.is_some() { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

/// The open tools of one page. They close when this is dropped.
pub struct Tools {
    main: Main,
    outer: Node,
    guest: Rc<Guest>,
}

impl View {
    /// Opens the developer tools of this page.
    pub fn tools(&self, main: Main) -> Option<Tools> {
        let around = unsafe {
            CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                HOST,
                PCWSTR::null(),
                WS_CHILD | WS_CLIPCHILDREN,
                0,
                0,
                100,
                100,
                Some(super::run::root()),
                None,
                Some(module()),
                None,
            )
        };
        let around = around.ok()?;
        let guest = Rc::new_cyclic(|me| Guest { around: Cell::new(around), win: Cell::new(None), web: self.web.clone(), at: Cell::default(), me: me.clone() });
        let outer = Node::new(What::Guest(Rc::downgrade(&guest)))?;
        self.web.when(|web, live| unsafe {
            // The engine brings its new window to the front. Where it may not, our button in the taskbar turns red and asks for attention.
            if web.frame().is_some_and(|f| f.is_active()) {
                let _ = AllowSetForegroundWindow(u32::try_from(web.world.browser()).unwrap_or(0));
            }
            let _ = live.core.OpenDevToolsWindow();
        });
        Some(Tools { main, outer, guest })
    }
}

impl Tools {
    /// Asks whether they are there and ready to be seen.
    pub fn ready(&self, done: impl Fn(bool) + 'static) {
        let guest = self.guest.clone();
        soon(self.main, move |_| done(guest.look()));
    }

    /// WebView2 lets nobody run a script in the tools' own page.
    pub fn ask(&self, _: &str, done: impl Fn(Result<String, String>) + 'static) {
        soon(self.main, move |_| done(Err("not on this system".into())));
    }

    /// A PNG of the tools, for tests.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        soon(self.main, move |_| done(None));
    }
}

impl Layer for Tools {
    fn outer(&self) -> &Node {
        &self.outer
    }

    fn inner(&self) -> Option<Rc<Web>> {
        None
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.outer.leave();
        self.guest.rest(None, false);
        let around = self.guest.around.get();
        if let Some(win) = self.guest.win.get() {
            let _ = unsafe { PostMessageW(Some(win), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        // The tools need a moment to go, and what is around them may go only after them.
        wait(self.main, Duration::from_secs(2), move |_| _ = unsafe { DestroyWindow(around) });
    }
}
