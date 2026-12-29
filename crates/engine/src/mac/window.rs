//! A window whose whole area is ours. The Mac's three buttons float over it.
use super::{Layer, Main, run::soon};
use crate::common::{Happened, Look, Place};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSView, NSViewFrameDidChangeNotification, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowButton, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSProcessInfo, NSString};
use std::{cell::Cell, ptr::NonNull, rc::Rc};

define_class!(
    /// Counts from the top left, like the pages do.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Holder;

    impl Holder {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

/// Who hears of it, and where the Mac's buttons belong.
type Heard = (Rc<dyn Fn(Happened)>, Rc<Cell<(f64, f64)>>);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Heard]
    struct Watcher;

    unsafe impl NSObjectProtocol for Watcher {}

    unsafe impl NSWindowDelegate for Watcher {
        #[unsafe(method(windowDidResize:))]
        fn resized(&self, note: &NSNotification) {
            self.settle(note);
            self.tell(Happened::Resized);
        }

        #[unsafe(method(windowDidMove:))]
        fn moved(&self, _: &NSNotification) {
            self.tell(Happened::Moved);
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn focused(&self, note: &NSNotification) {
            self.settle(note);
            self.tell(Happened::Focused);
        }

        #[unsafe(method(windowDidResignKey:))]
        fn blurred(&self, note: &NSNotification) {
            self.settle(note);
            self.tell(Happened::Blurred);
        }

        #[unsafe(method(windowDidEnterFullScreen:))]
        fn full(&self, _: &NSNotification) {
            self.tell(Happened::Full(true));
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn small(&self, note: &NSNotification) {
            self.settle(note);
            self.tell(Happened::Full(false));
        }

        // The app is told and ends itself, because something may have to be asked first.
        #[unsafe(method(windowShouldClose:))]
        fn closing(&self, _: &NSWindow) -> bool {
            self.tell(Happened::Closed);
            false
        }
    }
);

impl Watcher {
    /// The Mac has laid out the window again, and moved its buttons.
    fn settle(&self, note: &NSNotification) {
        if let Some(win) = note.object().and_then(|o| o.downcast::<NSWindow>().ok()) {
            settle(&win, self.ivars().1.get());
        }
    }

    fn tell(&self, what: Happened) {
        let heard = self.ivars().0.clone();
        soon(self.mtm(), move |_| heard(what));
    }
}

const BUTTONS: [NSWindowButton; 3] = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];

/// How wide the Mac's round buttons are, and how far apart. Since macOS 26 they are larger, but not for an app that says it was made with an older SDK, as this one has to
/// (see docs/decisions/0002-localhost-through-the-proxy.md). To such an app that version calls itself 16.
fn discs() -> (f64, f64) {
    if NSProcessInfo::processInfo().operatingSystemVersion().majorVersion >= 16 { (14., 23.) } else { (12., 20.) }
}

/// `x` and `y` are where the first round button begins, from the top left of the window.
fn settle(win: &NSWindow, (x, y): (f64, f64)) {
    let all: Vec<_> = BUTTONS.into_iter().filter_map(|kind| win.standardWindowButton(kind)).collect();
    let Some(bar) = all.first().and_then(|b| unsafe { b.superview() }) else { return };
    let Some(strip) = (unsafe { bar.superview() }).filter(|_| !win.styleMask().contains(NSWindowStyleMask::FullScreen)) else { return };
    let (disc, step) = discs();
    // The strip they are in has to reach down far enough, or they could not be clicked.
    let (tall, now) = (disc + 2. * y, strip.frame());
    let want = CGRect::new(CGPoint::new(now.origin.x, win.frame().size.height - tall), CGSize::new(now.size.width, tall));
    if now != want {
        strip.setFrame(want);
    }
    for (i, button) in all.iter().enumerate() {
        // The older kind is drawn 12 wide in the middle of 14 by 16.
        let own = if button.bounds().size.height > 15. { (CGSize::new(14., 16.), disc / 12.) } else { (CGSize::new(14., 14.), disc / 14.) };
        let size = CGSize::new(own.0.width * own.1, own.0.height * own.1);
        let middle = CGPoint::new(x + disc / 2. + step * i as f64, bar.bounds().size.height - y - disc / 2.);
        let to = CGRect::new(CGPoint::new(middle.x - size.width / 2., middle.y - size.height / 2.), size);
        let at = button.frame();
        let off = [at.origin.x - to.origin.x, at.origin.y - to.origin.y, at.size.width - size.width, at.size.height - size.height];
        if off.into_iter().any(|d| d.abs() > 0.01) {
            button.setFrame(to);
            button.setBoundsSize(own.0);
        }
    }
}

pub struct Window {
    pub(super) win: Retained<NSWindow>,
    holder: Retained<Holder>,
    pub(super) buttons: Rc<Cell<(f64, f64)>>,
    /// Hear when the Mac moves its buttons.
    guards: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    // The window itself does not keep it.
    _watcher: Retained<Watcher>,
}

/// The Mac moves its buttons back whenever it lays out the window: when it is shown, gets another size or leaves full screen. This undoes it before anything is drawn.
fn guards(win: &Retained<NSWindow>, at: &Rc<Cell<(f64, f64)>>) -> Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>> {
    let Some(close) = win.standardWindowButton(NSWindowButton::CloseButton) else { return Vec::new() };
    let strip = unsafe { close.superview().and_then(|v| v.superview()) };
    let views: [Option<Retained<NSView>>; 2] = [Some(Retained::into_super(Retained::into_super(close))), strip];
    let watch = |view: Retained<NSView>| {
        view.setPostsFrameChangedNotifications(true);
        let (win, at, busy) = (Weak::from_retained(win), at.clone(), Cell::new(false));
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            if let Some(win) = win.load().filter(|_| !busy.replace(true)) {
                settle(&win, at.get());
                busy.set(false);
                // Once more when the Mac is done, should it still be in the middle of something.
                let at = at.clone();
                soon(win.mtm(), move |_| settle(&win, at.get()));
            }
        });
        unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(NSViewFrameDidChangeNotification), Some(&view), None, &block)
        }
    };
    views.into_iter().flatten().map(watch).collect()
}

impl Drop for Window {
    fn drop(&mut self) {
        for guard in &self.guards {
            unsafe { NSNotificationCenter::defaultCenter().removeObserver(guard.as_ref()) };
        }
        // Letting go of it is not enough: while macOS itself still holds the window, it would stay on the screen with its buttons.
        self.win.setDelegate(None);
        if let Some(over) = self.win.parentWindow() {
            over.removeChildWindow(&self.win);
        }
        self.win.close();
    }
}

impl Window {
    pub fn new(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(look.width, look.height));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let win = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(main), area, style, NSBackingStoreType::Buffered, false) };
        win.setMinSize(CGSize::new(look.least.0, look.least.1));
        let window = Self::dressed(main, win, look, heard, true);
        window.win.center();
        window
    }

    /// What all our windows have in common.
    pub(super) fn dressed(main: Main, win: Retained<NSWindow>, look: &Look, heard: Rc<dyn Fn(Happened)>, frosted: bool) -> Self {
        let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(look.width, look.height));
        // Rust owns the window, so AppKit must not free it when it closes.
        unsafe { win.setReleasedWhenClosed(false) };
        win.setTitle(&NSString::from_str(look.title));
        win.setTitlebarAppearsTransparent(true);
        win.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        win.setBackgroundColor(Some(&NSColor::clearColor()));

        let grows = NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable;
        let holder: Retained<Holder> = unsafe { msg_send![Holder::alloc(main), initWithFrame: area] };
        holder.setAutoresizingMask(grows);
        if frosted {
            let glass = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(main), area);
            glass.setMaterial(NSVisualEffectMaterial::FullScreenUI);
            glass.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            glass.setState(NSVisualEffectState::FollowsWindowActiveState);
            glass.addSubview(&holder);
            win.setContentView(Some(&glass));
        } else {
            win.setContentView(Some(&holder));
        }
        let buttons = Rc::new(Cell::new(look.buttons));
        let watcher: Retained<Watcher> = unsafe { msg_send![super(Watcher::alloc(main).set_ivars((heard, buttons.clone()))), init] };
        win.setDelegate(Some(ProtocolObject::from_ref(&*watcher)));
        let guards = guards(&win, &buttons);
        let window = Self { win, holder, buttons, guards, _watcher: watcher };
        window.settle();
        window
    }

    /// Puts the Mac's buttons in their place.
    pub fn settle(&self) {
        settle(&self.win, self.buttons.get());
    }

    pub fn show(&self) {
        self.win.makeKeyAndOrderFront(None);
        self.settle();
    }

    /// You are working in it.
    pub fn active(&self) -> bool {
        self.win.isKeyWindow()
    }

    /// It can be seen, as far as this app knows.
    pub fn visible(&self) -> bool {
        self.win.isVisible() && !self.win.isMiniaturized()
    }

    pub fn size(&self) -> (f64, f64) {
        let s = self.holder.frame().size;
        (s.width, s.height)
    }

    pub fn set_title(&self, text: &str) {
        self.win.setTitle(&NSString::from_str(text));
        self.settle();
    }

    pub fn show_buttons(&self, yes: bool) {
        for kind in BUTTONS {
            if let Some(button) = self.win.standardWindowButton(kind) {
                button.setHidden(!yes);
            }
        }
    }

    /// Gives a view the keyboard.
    pub fn focus(&self, view: &dyn Layer) {
        if let Some(inner) = view.inner() {
            self.win.makeFirstResponder(Some(&inner));
        }
    }

    /// Lets the person move the window with the mouse button that is down now.
    pub fn drag(&self, main: Main) {
        if let Some(event) = objc2_app_kit::NSApplication::sharedApplication(main).currentEvent() {
            self.win.performWindowDragWithEvent(&event);
        }
    }

    /// For tests: there, but outside every screen, and without taking the keyboard from the program you use.
    pub fn show_aside(&self) {
        self.win.setFrameOrigin(CGPoint::new(-30000., -30000.));
        self.win.orderFrontRegardless();
    }

    /// For tests: a click on the red button.
    #[cfg(debug_assertions)]
    pub fn press_close(&self) {
        self.win.performClose(None);
    }

    /// For tests: the sizes of all windows of this app that are on the screen, whoever still knows them.
    #[cfg(debug_assertions)]
    pub fn on_screen(main: Main) -> Vec<(f64, f64)> {
        let all = objc2_app_kit::NSApplication::sharedApplication(main).windows();
        all.iter().filter(|w| w.isVisible()).map(|w| w.frame().size).map(|s| (s.width, s.height)).collect()
    }

    /// What the Mac does when a title bar is clicked twice.
    pub fn zoom(&self) {
        self.win.performZoom(None);
    }

    /// Puts a view on top of the others, or brings it back to the top.
    pub fn add(&self, view: &dyn Layer) {
        self.holder.addSubview(view.outer());
    }

    /// For tests: the mouse goes there, and may press its button. It is given to the view that a real one would reach.
    pub fn mouse(&self, x: f64, y: f64, press: bool) {
        use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
        let at = self.holder.convertPoint_toView(CGPoint::new(x, y), None);
        let Some(view) = self.win.contentView().and_then(|v| v.hitTest(at)) else { return };
        for kind in [NSEventType::MouseMoved, NSEventType::LeftMouseDown, NSEventType::LeftMouseUp].into_iter().take(if press { 3 } else { 1 }) {
            let flags = NSEventModifierFlags::empty();
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                at,
                flags,
                0.,
                self.win.windowNumber(),
                None,
                0,
                1,
                1.,
            );
            match event {
                Some(e) if kind == NSEventType::MouseMoved => view.mouseMoved(&e),
                Some(e) if kind == NSEventType::LeftMouseDown => view.mouseDown(&e),
                Some(e) => view.mouseUp(&e),
                None => {}
            }
        }
    }

    pub fn place(&self, view: &dyn Layer, at: Place) {
        view.outer().setFrame(CGRect::new(CGPoint::new(at.x, at.y), CGSize::new(at.width, at.height)));
        view.placed();
    }
}
