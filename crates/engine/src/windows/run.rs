//! The app's main loop. Windows and pages may only be touched from the main thread, so other threads hand their work over with `on_main`.
use super::{menu, tools, web, window};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    io::Write,
    marker::PhantomData,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicIsize, AtomicU32, AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, GlobalFree, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::CoTaskMemFree,
            Console::SetConsoleCtrlHandler,
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            LibraryLoader::GetModuleHandleW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{CF_UNICODETEXT, OleInitialize},
            Threading::{CreateMutexW, GetCurrentProcess, GetCurrentThreadId, TerminateProcess},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, SetCurrentProcessExplicitAppUserModelID},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, Result, w},
};

/// Proof of being on the main thread, after the app has started.
#[derive(Clone, Copy)]
pub struct Main(PhantomData<*const ()>);

static THREAD: AtomicU32 = AtomicU32::new(0);
/// A window that nobody sees. The system tells it about sleep and logging out, and it hears of work from other threads.
static ROOT: AtomicIsize = AtomicIsize::new(0);
static WORK: Mutex<VecDeque<Box<dyn FnOnce(Main) + Send>>> = Mutex::new(VecDeque::new());
static LATER: Mutex<Option<HashMap<usize, Box<dyn FnOnce(Main) + Send>>>> = Mutex::new(None);
static COUNT: AtomicUsize = AtomicUsize::new(1);
static NAMED: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));
const WORKS: u32 = WM_APP + 1;
const NEXTS: u32 = WM_APP + 2;
const AGAIN: u32 = WM_APP + 3;
const ENDS: u32 = WM_APP + 4;
const ROOT_CLASS: PCWSTR = w!("EngineRoot");

impl Main {
    pub fn new() -> Option<Self> {
        (THREAD.load(SeqCst) == unsafe { GetCurrentThreadId() }).then_some(Self(PhantomData))
    }
}

type Work = Box<dyn FnOnce(Main)>;

thread_local! {
    static LEAVING: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static QUITTING: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
    static WAKING: RefCell<Vec<std::rc::Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
    static CALLED: RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static KEY: Cell<Option<Instant>> = const { Cell::new(None) };
    static NEXT: RefCell<VecDeque<Work>> = const { RefCell::new(VecDeque::new()) };
    static WAITS: RefCell<HashMap<usize, Work>> = RefCell::default();
}

/// The text that a call gives away, which has to be freed.
pub(super) fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut out = PWSTR::null();
    if f(&mut out).is_err() || out.is_null() {
        return String::new();
    }
    unsafe {
        let text = String::from_utf16_lossy(out.as_wide());
        CoTaskMemFree(Some(out.as_ptr().cast()));
        text
    }
}

pub(super) fn yes(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut out = BOOL(0);
    f(&mut out).is_ok() && out.as_bool()
}

pub(super) fn module() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(HINSTANCE::from).unwrap_or_default()
}

/// What this program is called.
pub(super) fn title() -> HSTRING {
    NAMED.lock().map(|n| HSTRING::from(n.1.as_str())).unwrap_or_default()
}

pub(super) fn root() -> HWND {
    HWND(ROOT.load(SeqCst) as _)
}

/// Asked whenever the app is about to end. With no, it goes on.
pub fn on_quitting(_: Main, f: impl Fn() -> bool + 'static) {
    QUITTING.set(Some(Box::new(f)));
}

/// Runs this right before the app ends, however it is ended.
pub fn on_leaving(_: Main, f: impl Fn() + 'static) {
    LEAVING.set(Some(Box::new(f)));
}

/// Runs this whenever the computer wakes from sleep.
pub fn on_waking(_: Main, f: impl Fn() + 'static) {
    WAKING.with_borrow_mut(|w| w.push(std::rc::Rc::new(f)));
}

/// Says what this program is called, so that the taskbar keeps its windows together under its icon. Comes before everything else.
pub fn named(id: &str, name: &str) {
    if let Ok(mut n) = NAMED.lock() {
        *n = (id.into(), name.into());
    }
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id));
    }
}

/// False when the app is running already. Then that one is told, which hears it as `again`, and this one has to end.
pub fn first(id: &str, again: impl Fn() + 'static) -> bool {
    unsafe {
        // It is held for as long as this program runs.
        let there = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{id}"))).is_ok() && GetLastError() == ERROR_ALREADY_EXISTS;
        if !there {
            CALLED.set(Some(std::rc::Rc::new(again)));
            return true;
        }
        // The other one may only just be starting.
        for _ in 0..40 {
            if let Ok(other) = FindWindowW(ROOT_CLASS, &HSTRING::from(id)) {
                let mut pid = 0;
                GetWindowThreadProcessId(other, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(other), AGAIN, WPARAM(0), LPARAM(0));
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

unsafe extern "system" fn hears(win: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(main) = Main::new() else { return unsafe { DefWindowProcW(win, what, w, l) } };
    match what {
        // One piece of work for each message, and the next message comes first: the work may open a menu or a question, which has a loop of its own.
        WORKS => {
            let (work, more) = WORK.lock().map(|mut q| (q.pop_front(), !q.is_empty())).unwrap_or_default();
            if more {
                nudge(WORKS);
            }
            if let Some(work) = work {
                work(main);
            }
        }
        NEXTS => {
            let (work, more) = NEXT.with_borrow_mut(|q| (q.pop_front(), !q.is_empty()));
            if more {
                nudge(NEXTS);
            }
            if let Some(work) = work {
                work(main);
            }
        }
        WM_TIMER => {
            unsafe {
                let _ = KillTimer(Some(win), w.0);
            }
            let work = LATER.lock().ok().and_then(|mut all| all.as_mut()?.remove(&w.0));
            if let Some(work) = work {
                work(main);
            } else if let Some(work) = WAITS.with_borrow_mut(|all| all.remove(&w.0)) {
                work(main);
            }
        }
        AGAIN => {
            if let Some(f) = CALLED.with_borrow(Clone::clone) {
                f();
            }
        }
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            for f in WAKING.with_borrow(Clone::clone) {
                f();
            }
        }
        WM_SETTINGCHANGE => window::repaint_all(),
        // Logging out and shutting down end the app too. What it has started must not stay behind.
        WM_ENDSESSION if w.0 != 0 => end(),
        ENDS => end(),
        _ => return unsafe { DefWindowProcW(win, what, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn stopped(_: u32) -> BOOL {
    unsafe {
        let _ = PostMessageW(Some(root()), ENDS, WPARAM(0), LPARAM(0));
    }
    // The system ends the program when this returns, so the main thread gets a moment for its last work.
    std::thread::sleep(Duration::from_secs(4));
    true.into()
}

fn tell(words: &str) {
    let name = NAMED.lock().map(|n| n.1.clone()).unwrap_or_default();
    eprintln!("{words}");
    unsafe {
        MessageBoxW(None, &HSTRING::from(words), &HSTRING::from(name), MB_OK | MB_ICONERROR);
    }
}

/// Starts the app and calls `start` once it is ready. Returns when the app ends.
pub fn run(_quiet: bool, start: impl FnOnce(Main) + 'static) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        let class = WNDCLASSW { lpfnWndProc: Some(hears), hInstance: module(), lpszClassName: ROOT_CLASS, ..Default::default() };
        RegisterClassW(&class);
        let id = NAMED.lock().map(|n| n.0.clone()).unwrap_or_default();
        // Windows that hear only messages meant for them are not told about sleep and logging out, so this is a usual one that is never shown.
        let made = CreateWindowExW(WS_EX_TOOLWINDOW, ROOT_CLASS, &HSTRING::from(id), WS_POPUP, 0, 0, 0, 0, None, None, Some(module()), None);
        let Ok(win) = made else { return tell("There is no screen to open a window on") };
        ROOT.store(win.0 as isize, SeqCst);
        let _ = SetConsoleCtrlHandler(Some(stopped), true);
        let version = text(|v| GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), v));
        if version.is_empty() {
            return tell(
                "Pages need Microsoft Edge WebView2, which is part of Windows 11 but missing here. Get the \u{201c}Evergreen Bootstrapper\u{201d} from Microsoft\u{2019}s WebView2 page, then start this app again.",
            );
        }
        menu::dress();
        window::classes();
        tools::classes();
        let Some(main) = Main::new() else { return };
        soon(main, start);
        if WORK.lock().is_ok_and(|q| !q.is_empty()) {
            nudge(WORKS);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn end() -> ! {
    LEAVING.with_borrow(|f| f.iter().for_each(|f| f()));
    // Pages that are closed write down what they still hold, such as logins.
    if web::close_all() {
        let start = Instant::now();
        let mut m = MSG::default();
        while start.elapsed() < Duration::from_millis(400) {
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.hwnd != root() {
                        DispatchMessageW(&m);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let _ = std::io::stdout().flush();
    unsafe {
        // A usual exit takes everything apart first, in no order, and windows and pages do not survive that. What has to be put away was put away above.
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::abort()
}

pub fn quit(_: Main) {
    if QUITTING.with_borrow(|f| f.as_ref().is_none_or(|f| f())) {
        end();
    }
}

/// Puts text on the clipboard.
pub fn copy(_: Main, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        // Another program may be looking at it right now.
        if !(0..10).any(|_| {
            OpenClipboard(Some(root())).is_ok() || {
                std::thread::sleep(Duration::from_millis(5));
                false
            }
        }) {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(room) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let to = GlobalLock(room).cast::<u16>();
            if !to.is_null() {
                to.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
                let _ = GlobalUnlock(room);
            }
            // The system owns it from here on, unless it did not take it.
            if SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(room.0))).is_err() {
                let _ = GlobalFree(Some(room));
            }
        }
        let _ = CloseClipboard();
    }
}

/// When a key was last pressed in this app.
pub fn last_key() -> Option<Instant> {
    KEY.get()
}

pub(super) fn key_pressed() {
    KEY.set(Some(Instant::now()));
}

/// Shows a file in the file manager.
pub fn reveal(path: &Path) {
    unsafe {
        let item = ILCreateFromPathW(&HSTRING::from(path));
        if !item.is_null() {
            let _ = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
        }
    }
}

fn nudge(what: u32) {
    unsafe {
        let _ = PostMessageW(Some(root()), what, WPARAM(0), LPARAM(0));
    }
}

pub fn on_main(work: impl FnOnce(Main) + Send + 'static) {
    let first = WORK.lock().is_ok_and(|mut q| {
        q.push_back(Box::new(work));
        q.len() == 1
    });
    // Before the main loop has started there is nobody to nudge. It looks for itself then.
    if first && ROOT.load(SeqCst) != 0 {
        nudge(WORKS);
    }
}

/// For work that starts and ends on the main thread but must not happen in the middle of what is going on now.
pub fn soon(_: Main, work: impl FnOnce(Main) + 'static) {
    let first = NEXT.with_borrow_mut(|n| {
        n.push_back(Box::new(work));
        n.len() == 1
    });
    if first {
        nudge(NEXTS);
    }
}

/// The same as `soon`, after a while.
pub(super) fn wait(_: Main, time: Duration, work: impl FnOnce(Main) + 'static) {
    let id = COUNT.fetch_add(1, SeqCst);
    WAITS.with_borrow_mut(|all| all.insert(id, Box::new(work)));
    unsafe { SetTimer(Some(root()), id, u32::try_from(time.as_millis()).unwrap_or(u32::MAX), None) };
}

/// The same as `on_main`, after a while.
pub fn later(wait: Duration, work: impl FnOnce(Main) + Send + 'static) {
    if wait.is_zero() {
        return on_main(work);
    }
    let set = move |_: Main| {
        let id = COUNT.fetch_add(1, SeqCst);
        if let Ok(mut all) = LATER.lock() {
            all.get_or_insert_default().insert(id, Box::new(work));
        }
        unsafe {
            SetTimer(Some(root()), id, u32::try_from(wait.as_millis()).unwrap_or(u32::MAX), None);
        }
    };
    // Only the main thread can set a timer for its own window.
    match Main::new() {
        Some(main) => set(main),
        None => on_main(set),
    }
}
