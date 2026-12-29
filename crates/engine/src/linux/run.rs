//! The app's main loop. Windows and pages may only be touched from the main thread, so other threads hand their work over with `on_main`.
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    io::Write,
    marker::PhantomData,
    time::{Duration, Instant},
};

/// Proof of being on the main thread, after GTK has started.
#[derive(Clone, Copy)]
pub struct Main(PhantomData<*const ()>);

impl Main {
    pub fn new() -> Option<Self> {
        gtk::is_initialized_main_thread().then_some(Self(PhantomData))
    }
}

type Work = Box<dyn FnOnce(Main)>;

thread_local! {
    static LEAVING: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static QUITTING: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
    static KEY: Cell<Option<Instant>> = const { Cell::new(None) };
    static NEXT: RefCell<Vec<Work>> = const { RefCell::new(Vec::new()) };
    static BUS: RefCell<Option<gio::DBusConnection>> = const { RefCell::new(None) };
}

/// Asked whenever the app is about to end. With no, it goes on.
pub fn on_quitting(_: Main, f: impl Fn() -> bool + 'static) {
    QUITTING.set(Some(Box::new(f)));
}

/// Runs this right before the app ends, however it is ended.
pub fn on_leaving(_: Main, f: impl Fn() + 'static) {
    LEAVING.set(Some(Box::new(f)));
}

/// Runs this whenever the computer wakes from sleep. The system's login service tells of it, where there is one.
pub fn on_waking(_: Main, f: impl Fn() + 'static) {
    gio::bus_get(gio::BusType::System, None::<&gio::Cancellable>, move |bus| {
        let Ok(bus) = bus else { return };
        let who = Some("org.freedesktop.login1");
        #[allow(deprecated)]
        bus.signal_subscribe(
            who,
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, what| {
                if what.n_children() > 0 && what.child_value(0).get::<bool>() == Some(false) {
                    f();
                }
            },
        );
        BUS.set(Some(bus));
    });
}

/// Without a graphics card, as in many virtual machines, WebKit's usual way to hand over what it has drawn takes a second for each picture of a large window that one
/// can see through, and the phone's is one. Its older way takes no time there. Whoever has set the variable has chosen already.
fn suit_the_screen() {
    const OLDER: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    let cards = std::fs::read_dir("/dev/dri").into_iter().flatten().flatten();
    if std::env::var_os(OLDER).is_none() && !cards.into_iter().any(|c| c.file_name().to_string_lossy().starts_with("renderD")) {
        // SAFETY: `named` is called before anything else, so there is no other thread that could read the variables meanwhile.
        unsafe { std::env::set_var(OLDER, "1") };
    }
}

/// Says what this program is called, so that the desktop finds its icon. Comes before everything else, and before any other thread.
pub fn named(id: &str, name: &str) {
    suit_the_screen();
    glib::set_prgname(Some(id));
    glib::set_application_name(name);
}

/// False when the app is running already. Then that one is told, which hears it as `again`, and this one has to end.
pub fn first(id: &str, again: impl Fn() + 'static) -> bool {
    let app = gio::Application::new(Some(id), gio::ApplicationFlags::FLAGS_NONE);
    // Without a session bus nobody can tell.
    if app.register(None::<&gio::Cancellable>).is_err() {
        return true;
    }
    if app.is_remote() {
        app.activate();
        return false;
    }
    app.connect_activate(move |_| again());
    // It listens for as long as it is there.
    std::mem::forget(app);
    true
}

/// WebKit builds a sandbox around its pages and ends the whole program when it may not. Ubuntu allows it only to programs that are named in a file of its own.
fn no_sandbox() -> bool {
    let by_itself = std::env::var_os("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS").is_some() || std::path::Path::new("/.flatpak-info").exists();
    let quiet = std::process::Stdio::null;
    let tried = std::process::Command::new("bwrap").args(["--unshare-user", "--ro-bind", "/", "/", "true"]).stdout(quiet()).stderr(quiet()).status();
    !by_itself && tried.is_ok_and(|s| !s.success())
}

/// Starts the app and calls `start` once it is ready. Returns when the app ends.
pub fn run(_quiet: bool, start: impl FnOnce(Main) + 'static) {
    if let Err(e) = gtk::init() {
        eprintln!("There is no screen to open a window on ({e})");
        return;
    }
    let Some(main) = Main::new() else { return };
    super::window::dress(main);
    if let Some(id) = glib::prgname() {
        gtk::Window::set_default_icon_name(&id);
    }
    // Logging out, shutting down and Ctrl+C in a terminal end the app too. What it has started must not stay behind.
    for signal in [1, 2, 15] {
        glib_unix::unix_signal_add_local(signal, || end());
    }
    if no_sandbox() {
        let detail = "This system does not let the app build the sandbox that keeps websites apart from your files. On Ubuntu, install the .deb package: it asks for this permission.";
        eprintln!("No page can be opened here. {detail}");
        let say = gtk::AlertDialog::builder().modal(true).message("No page can be opened here").detail(detail).buttons(["Close"]).build();
        say.choose(None::<&gtk::Window>, None::<&gio::Cancellable>, |_| end());
    } else {
        soon(main, start);
    }
    glib::MainLoop::new(None, false).run();
}

fn end() -> ! {
    LEAVING.with_borrow(|f| f.iter().for_each(|f| f()));
    let _ = std::io::stdout().flush();
    unsafe extern "C" {
        safe fn _exit(code: i32) -> !;
    }
    // A usual exit takes everything apart first, in no order, and windows and pages do not survive that. What has to be put away was put away above.
    _exit(0)
}

pub fn quit(_: Main) {
    if QUITTING.with_borrow(|f| f.as_ref().is_none_or(|f| f())) {
        end();
    }
}

/// Puts text on the clipboard.
pub fn copy(_: Main, text: &str) {
    if let Some(display) = gdk::Display::default() {
        display.clipboard().set_text(text);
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
pub fn reveal(path: &std::path::Path) {
    gtk::FileLauncher::new(Some(&gio::File::for_path(path))).open_containing_folder(None::<&gtk::Window>, None::<&gio::Cancellable>, |_| {});
}

fn post(wait: Duration, work: impl FnOnce(Main) + Send + 'static) {
    let mut work = Some(work);
    let f = move || {
        if let Some((work, main)) = work.take().zip(Main::new()) {
            work(main);
        }
        glib::ControlFlow::Break
    };
    let source =
        if wait.is_zero() { glib::idle_source_new(None, glib::Priority::DEFAULT, f) } else { glib::timeout_source_new(wait, None, glib::Priority::DEFAULT, f) };
    source.attach(Some(&glib::MainContext::default()));
}

pub fn on_main(work: impl FnOnce(Main) + Send + 'static) {
    post(Duration::ZERO, work);
}

/// For work that starts and ends on the main thread but must not happen in the middle of what is going on now.
pub fn soon(_: Main, work: impl FnOnce(Main) + 'static) {
    let first = NEXT.with_borrow_mut(|n| {
        n.push(Box::new(work));
        n.len() == 1
    });
    if first {
        on_main(|main| {
            for work in NEXT.take() {
                work(main);
            }
        });
    }
}

/// The same as `on_main`, after a while.
pub fn later(wait: Duration, work: impl FnOnce(Main) + Send + 'static) {
    post(wait, work);
}
