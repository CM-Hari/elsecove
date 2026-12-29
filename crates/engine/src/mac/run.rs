//! The app's main loop. Windows and pages may only be touched from the main thread, so other threads hand their work over with `on_main`.
use super::Main;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply, NSEvent, NSEventMask, NSPasteboard,
    NSPasteboardTypeString, NSWorkspace, NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSOperationQueue, NSString};
use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
    time::{Duration, Instant},
};

type Start = Cell<Option<Box<dyn FnOnce(Main)>>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Start]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _: &NSNotification) {
            if let Some(start) = self.ivars().take() {
                start(self.mtm());
            }
        }

        // However the app is ended, it can still say no.
        #[unsafe(method(applicationShouldTerminate:))]
        fn may_end(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            let yes = QUITTING.with_borrow(|f| f.as_ref().is_none_or(|f| f()));
            if yes { NSApplicationTerminateReply::TerminateNow } else { NSApplicationTerminateReply::TerminateCancel }
        }

        // The Dock, logging out and shutting down end the app too.
        #[unsafe(method(applicationWillTerminate:))]
        fn ending(&self, _: &NSNotification) {
            LEAVING.with_borrow(|f| f.iter().for_each(|f| f()));
        }
    }
);

thread_local! {
    static LEAVING: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static QUITTING: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
}

/// Asked whenever the app is about to end. With no, it goes on.
pub fn on_quitting(_: Main, f: impl Fn() -> bool + 'static) {
    QUITTING.set(Some(Box::new(f)));
}

/// Runs this right before the app ends, however it is ended.
pub fn on_leaving(_: Main, f: impl Fn() + 'static) {
    LEAVING.set(Some(Box::new(f)));
}

/// Runs this whenever the Mac wakes from sleep.
pub fn on_waking(_: Main, f: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| f());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // It listens as long as the app runs, so what stops it is not kept.
    let _ =
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, Some(&NSOperationQueue::mainQueue()), &block) };
}

/// Starts the app and calls `start` once it is ready. Returns when the app ends. `quiet` keeps it out of the Dock and never brings it to the front.
pub fn run(quiet: bool, start: impl FnOnce(Main) + 'static) {
    let Some(main) = Main::new() else { return };
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(if quiet { NSApplicationActivationPolicy::Accessory } else { NSApplicationActivationPolicy::Regular });
    let this = Delegate::alloc(main).set_ivars(Cell::new(Some(Box::new(start))));
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    watch_keys();
    super::hands::watch_touches(main);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
}

pub fn quit(main: Main) {
    NSApplication::sharedApplication(main).terminate(None);
}

/// Puts text on the clipboard.
pub fn copy(_: Main, text: &str) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

thread_local! { static KEY: Cell<Option<Instant>> = const { Cell::new(None) }; }

/// When a key was last pressed in this app.
pub fn last_key() -> Option<Instant> {
    KEY.get()
}

fn watch_keys() {
    let block = RcBlock::new(|event: NonNull<NSEvent>| {
        KEY.set(Some(Instant::now()));
        event.as_ptr()
    });
    // It watches as long as the app runs, so what stops it is not kept.
    let _ = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
}

/// Shows a file in the Finder.
pub fn reveal(path: &std::path::Path) {
    let url = objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&objc2_foundation::NSArray::from_retained_slice(&[url]));
}

pub fn on_main(work: impl FnOnce(Main) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(main) = Main::new() {
            work(main);
        }
    });
}

type Work = Box<dyn FnOnce(Main)>;
thread_local! { static NEXT: RefCell<Vec<Work>> = const { RefCell::new(Vec::new()) }; }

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
    let Ok(when) = DispatchTime::try_from(wait) else { return };
    let _ = DispatchQueue::main().after(when, move || {
        if let Some(main) = Main::new() {
            work(main);
        }
    });
}
