//! What a drawn phone needs: a see-through window, a drawing with a hole in it, and behind the hole a page that believes it is on a phone.
use super::{
    Layer, Main, View, Window,
    page::{self, Hear},
};
use crate::common::{Display, Dress, Happened, Look, Own, Place, Site};
use block2::RcBlock;
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSApplication, NSAutoresizingMaskOptions, NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation,
    NSDeviceRGBColorSpace, NSEvent, NSGraphicsContext, NSImage, NSImageScaling, NSImageView, NSScreen, NSView, NSWindow, NSWindowOrderingMode,
    NSWindowStyleMask,
};
#[cfg(debug_assertions)]
use objc2_app_kit::{NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDate, NSDateFormatter, NSDictionary, NSEdgeInsets, NSError, NSLocale, NSNumber, NSObject, NSObjectProtocol, NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKSnapshotConfiguration, WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
    WKWebView, WKWebViewConfiguration,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayScreenSize(display: u32) -> CGSize;
}

fn top(main: Main) -> f64 {
    NSScreen::screens(main).firstObject().map_or(0., |s| s.frame().size.height)
}

fn turned(main: Main, r: CGRect) -> Place {
    Place { x: r.origin.x, y: top(main) - r.origin.y - r.size.height, width: r.size.width, height: r.size.height }
}

pub fn displays(main: Main) -> Vec<Display> {
    NSScreen::screens(main)
        .iter()
        .map(|s| {
            let id = s
                .deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))
                .and_then(|n| n.downcast::<NSNumber>().ok())
                .map_or(0, |n| n.unsignedIntValue());
            let wide = unsafe { CGDisplayScreenSize(id) }.width;
            Display { id, area: turned(main, s.visibleFrame()), per: (80. ..3000.).contains(&wide).then(|| s.frame().size.width / wide) }
        })
        .collect()
}

/// Where the mouse is.
pub fn mouse(main: Main) -> (f64, f64) {
    let p = NSEvent::mouseLocation();
    (p.x, top(main) - p.y)
}

/// The app is the one being used now.
pub fn active(main: Main) -> bool {
    NSApplication::sharedApplication(main).isActive()
}

/// The time as it stands in the name of a picture: 2026-01-31 at 09.41.00.
pub fn stamp() -> String {
    let format = NSDateFormatter::new();
    format.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(ns_string!("en_US_POSIX"))));
    format.setDateFormat(Some(ns_string!("yyyy-MM-dd 'at' HH.mm.ss")));
    format.stringFromDate(&NSDate::now()).to_string()
}

pub fn dark(main: Main) -> bool {
    NSApplication::sharedApplication(main).effectiveAppearance().name().to_string().contains("Dark")
}

define_class!(
    /// The Mac would push a window that is taller than the screen back onto it.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    pub(super) struct Glass;

    impl Glass {
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, frame: CGRect, _: Option<&NSScreen>) -> CGRect {
            frame
        }

        // Without a title bar it would not be given the keyboard.
        #[unsafe(method(canBecomeKeyWindow))]
        fn keys(&self) -> bool {
            true
        }
    }
);

impl Window {
    /// A window of which only what is drawn in it can be seen.
    pub fn glass(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(look.width, look.height));
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView;
        let win: Retained<Glass> = unsafe { msg_send![Glass::alloc(main), initWithContentRect: area, styleMask: style, backing: 2usize, defer: false] };
        let win = win.into_super();
        win.setOpaque(false);
        win.setHasShadow(false);
        Self::dressed(main, win, look, heard, false)
    }

    /// A see-through window as large as the whole screen that another one is on.
    pub fn veil(main: Main, title: &str, heard: Rc<dyn Fn(Happened)>, on: &Window) -> Self {
        let area = on.win.screen().or_else(|| NSScreen::mainScreen(main)).map_or(on.win.frame(), |s| s.frame());
        let win: Retained<Glass> =
            unsafe { msg_send![Glass::alloc(main), initWithContentRect: area, styleMask: NSWindowStyleMask::Borderless, backing: 2usize, defer: false] };
        let win = win.into_super();
        win.setOpaque(false);
        win.setHasShadow(false);
        Self::dressed(main, win, &Look { title, width: area.size.width, height: area.size.height, least: (0., 0.), buttons: (0., 0.) }, heard, false)
    }

    /// In front of everything, the menu bar and the Dock too, or where any window is.
    pub fn topmost(&self, yes: bool) {
        self.win.setLevel(if yes { 25 } else { 0 });
    }

    pub fn bounds(&self, main: Main) -> Place {
        turned(main, self.win.frame())
    }

    pub fn put(&self, main: Main, to: Place, glide: bool) {
        let frame = CGRect::new(CGPoint::new(to.x, top(main) - to.y - to.height), CGSize::new(to.width, to.height));
        if glide {
            let slow: Retained<NSWindow> = unsafe { msg_send![&*self.win, animator] };
            slow.setFrame_display(frame, true);
        } else {
            self.win.setFrame_display(frame, true);
        }
        self.settle();
    }

    /// Moves the Mac's own buttons.
    pub fn lights(&self, at: (f64, f64)) {
        self.buttons.set(at);
        self.settle();
    }

    /// Hands every click to whatever is behind it.
    pub fn through(&self, yes: bool) {
        self.win.setIgnoresMouseEvents(yes);
    }

    /// Shows it without taking the keyboard from the window you use.
    pub fn appear(&self) {
        self.win.orderFront(None);
    }

    /// Floats above the app's other windows, or lies just above this one.
    pub fn float(&self, yes: bool, over: &Window) {
        self.win.setLevel(if yes { 3 } else { 0 });
        if !yes && !over.win.isMiniaturized() {
            self.win.orderWindow_relativeTo(NSWindowOrderingMode::Above, over.win.windowNumber());
        }
    }

    /// For tests: a mouse button goes down (0), moves (1) or comes up (2) here, without the Mac's own mouse.
    #[cfg(debug_assertions)]
    pub fn finger(&self, x: f64, y: f64, what: u8) {
        let kind = [NSEventType::LeftMouseDown, NSEventType::LeftMouseDragged, NSEventType::LeftMouseUp][usize::from(what.min(2))];
        let at = CGPoint::new(x, self.win.frame().size.height - y);
        let now = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            at,
            NSEventModifierFlags::empty(),
            now,
            self.win.windowNumber(),
            None,
            0,
            1,
            if what == 2 { 0. } else { 1. },
        );
        if let Some(event) = event {
            self.win.sendEvent(&event);
        }
    }

    pub fn is_front(&self) -> bool {
        self.win.isKeyWindow()
    }
}

define_class!(
    /// A page that takes the first click even when another window was in front, and the keyboard only when it needs it.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<bool>]
    struct Sheet;

    impl Sheet {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn first_responder(&self) -> bool {
            self.ivars().get()
        }

        // A new window would give the first one it finds the keyboard, and WebKit would then put the caret in the page's first field.
        #[unsafe(method(canBecomeKeyView))]
        fn key_view(&self) -> bool {
            false
        }
    }
);

fn sheet(main: Main, config: &WKWebViewConfiguration, types: bool) -> Retained<WKWebView> {
    let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(400., 700.));
    let this = Sheet::alloc(main).set_ivars(Cell::new(types));
    let web: Retained<Sheet> = unsafe { msg_send![super(this), initWithFrame: area, configuration: config] };
    web.into_super()
}

#[derive(Default)]
struct Gap {
    hole: Option<Place>,
    covers: Vec<Place>,
}

define_class!(
    /// Lies over the page and lets clicks through where the page can be seen.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Gap>]
    struct Pane;

    impl Pane {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit(&self, at: CGPoint) -> Option<Retained<NSView>> {
            if self.shows_page(at) { None } else { unsafe { msg_send![super(self), hitTest: at] } }
        }
    }
);

impl Pane {
    fn shows_page(&self, at: CGPoint) -> bool {
        let p = self.convertPoint_fromView(at, unsafe { self.superview() }.as_deref());
        let gap = self.ivars().borrow();
        let on = |r: &Place| p.x >= r.x && p.y >= r.y && p.x < r.x + r.width && p.y < r.y + r.height;
        gap.hole.as_ref().is_some_and(on) && !gap.covers.iter().any(on)
    }
}

/// The drawing around the page.
pub struct Drawing {
    pane: Retained<Pane>,
    pub view: View,
}

impl Drawing {
    pub fn new(main: Main, own: Own) -> Self {
        let view = View::own_on(main, own, |main, config| sheet(main, config, false));
        let pane: Retained<Pane> = unsafe { msg_send![super(Pane::alloc(main).set_ivars(RefCell::default())), init] };
        pane.addSubview(view.outer());
        Self { pane, view }
    }

    /// Where the page shows through, and what lies over it there.
    pub fn open(&self, hole: Option<Place>, covers: Vec<Place>) {
        self.pane.ivars().replace(Gap { hole, covers });
    }

    /// Whether the drawing may have the keyboard now, for an address typed on the phone.
    pub fn types(&self, yes: bool) {
        if let Some(sheet) = self.view.web.downcast_ref::<Sheet>() {
            sheet.ivars().set(yes);
        }
    }
}

impl Layer for Drawing {
    fn outer(&self) -> &NSView {
        &self.pane
    }

    fn inner(&self) -> Option<Retained<NSView>> {
        self.view.inner()
    }

    fn placed(&self) {
        let size = self.pane.frame().size;
        self.view.outer().setFrame(CGRect::new(CGPoint::new(0., 0.), size));
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<dyn Fn(String)>]
    struct Ear;

    unsafe impl NSObjectProtocol for Ear {}

    unsafe impl WKScriptMessageHandler for Ear {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            if !unsafe { message.frameInfo().isMainFrame() } {
                return;
            }
            if let Ok(text) = unsafe { message.body() }.downcast::<NSString>() {
                let (f, text) = (self.ivars().clone(), text.to_string());
                super::soon(self.mtm(), move |_| f(text));
            }
        }
    }
);

const HIDDEN: &str = "beside";

fn beside(main: Main) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(HIDDEN), main) }
}

impl View {
    /// The page in a phone. `heard` gets what the scripts beside it post to `app`.
    pub fn phone(main: Main, site: &Site, heard: Rc<dyn Fn(String)>, said: Hear) -> Self {
        let config = page::config(main, site);
        unsafe {
            config.preferences().setElementFullscreenEnabled(false);
            let ear: Retained<Ear> = msg_send![super(Ear::alloc(main).set_ivars(heard)), init];
            config.userContentController().addScriptMessageHandler_contentWorld_name(ProtocolObject::from_ref(&*ear), &beside(main), ns_string!("app"));
            // A finger leaves no scroll bars. The page cannot see this rule or take it back.
            let class = objc2::runtime::AnyClass::get(c"_WKUserStyleSheet");
            let control = config.userContentController();
            if let Some(class) =
                class.filter(|c| c.instance_method(sel!(initWithSource:forMainFrameOnly:)).is_some() && control.respondsToSelector(sel!(_addUserStyleSheet:)))
            {
                let rule = ns_string!("::-webkit-scrollbar { display: none !important; }");
                let bare: *mut AnyObject = msg_send![class, alloc];
                let made: *mut AnyObject = msg_send![bare, initWithSource: rule, forMainFrameOnly: false];
                if let Some(made) = Retained::from_raw(made) {
                    let _: () = msg_send![&*control, _addUserStyleSheet: &*made];
                }
            }
        }
        let view = Self::around(main, sheet(main, &config, true));
        view.listened(main, said, site)
    }

    pub fn dress(&self, main: Main, d: &Dress) {
        unsafe {
            self.web.setCustomUserAgent(Some(&NSString::from_str(d.agent)));
            self.ground(if d.dark { 0.071 } else { 1. });
            let name = if d.dark { ns_string!("NSAppearanceNameDarkAqua") } else { ns_string!("NSAppearanceNameAqua") };
            self.web.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
            let control = self.web.configuration().userContentController();
            control.removeAllUserScripts();
            super::hands::tells(main, &control);
            if let Some(teller) = d.teller {
                super::ears::tells(main, &control, teller);
            }
            let start = WKUserScriptInjectionTime::AtDocumentStart;
            for text in d.open {
                control.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    WKUserScript::alloc(main),
                    &NSString::from_str(text),
                    start,
                    false,
                ));
            }
            for text in d.beside {
                control.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(main),
                    &NSString::from_str(text),
                    start,
                    false,
                    &beside(main),
                ));
            }
        }
    }

    /// Runs a script beside the page and gives what it answers, if that is a text.
    pub fn beside(&self, main: Main, text: &str, done: impl Fn(Option<String>) + 'static) {
        let block = RcBlock::new(move |got: *mut AnyObject, _: *mut NSError| {
            done(unsafe { got.as_ref() }.and_then(|g| g.downcast_ref::<NSString>()).map(|s| s.to_string()));
        });
        unsafe { self.web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(&NSString::from_str(text), None, &beside(main), Some(&block)) };
    }

    /// Shows the page at this size, however wide it believes to be.
    pub fn scale(&self, k: f64) {
        if (unsafe { self.web.pageZoom() } - k).abs() > 1e-6 {
            unsafe { self.web.setPageZoom(k) };
        }
    }

    /// How many real pixels go into a point of this view.
    pub fn ratio(&self, by: f64) {
        if self.web.respondsToSelector(sel!(_setOverrideDeviceScaleFactor:)) {
            let _: () = unsafe { msg_send![&*self.web, _setOverrideDeviceScaleFactor: by] };
        }
    }

    /// How much shorter the page is while the browser's bars are out.
    pub fn shrinks(&self, by: f64) {
        if self.web.respondsToSelector(sel!(setMinimumViewportInset:maximumViewportInset:)) {
            let inset = |bottom| NSEdgeInsets { top: 0., left: 0., bottom, right: 0. };
            unsafe { self.web.setMinimumViewportInset_maximumViewportInset(inset(0.), inset(by)) };
        }
    }

    /// Lies behind a screen with round corners, of which the page may take only a part. Both places are the window's.
    pub fn sit(&self, screen: Place, radius: f64, page: Place) {
        self.outer().setFrame(CGRect::new(CGPoint::new(screen.x, screen.y), CGSize::new(screen.width, screen.height)));
        self.round(radius);
        self.web.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
        // WebKit draws a page in tiles. Between two real pixels, their edges would show as thin lines across it.
        let real = self.web.window().map_or(2., |w| w.backingScaleFactor());
        let on = |v: f64| (v * real).round() / real;
        let low = screen.height - (on(page.y) - screen.y) - page.height;
        let at = CGRect::new(CGPoint::new(on(page.x) - screen.x, low), CGSize::new(page.width, page.height));
        self.web.setFrame(at);
        super::glass::follow(self.outer(), at);
    }

    /// Lays a picture over the page, exactly where it is now, so that it can change its shape unseen. Without one, takes it away.
    pub fn cover(&self, main: Main, with: Option<&Shot>) {
        for old in self.outer().subviews().iter().filter_map(|v| v.downcast::<NSImageView>().ok()) {
            old.removeFromSuperview();
        }
        if let Some(shot) = with {
            let view = NSImageView::initWithFrame(NSImageView::alloc(main), self.web.frame());
            view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            view.setImage(Some(&shot.0));
            self.outer().addSubview(&view);
        }
    }

    /// The page goes on, but cannot be seen. A picture of it can still be taken.
    pub fn fade(&self, yes: bool) {
        self.outer().setAlphaValue(if yes { 0. } else { 1. });
    }

    pub fn mute(&self, yes: bool) {
        if self.web.respondsToSelector(sel!(_setPageMuted:)) {
            let _: () = unsafe { msg_send![&*self.web, _setPageMuted: usize::from(yes)] };
        }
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
    pub fn shot(&self, main: Main, part: Option<Place>, wide: f64, done: impl Fn(Option<Shot>) + 'static) {
        let how = unsafe { WKSnapshotConfiguration::new(main) };
        let points = self.web.window().map_or(2., |w| w.backingScaleFactor());
        unsafe {
            if let Some(p) = part {
                how.setRect(CGRect::new(CGPoint::new(p.x, p.y), CGSize::new(p.width, p.height)));
            }
            how.setSnapshotWidth(Some(&NSNumber::new_f64(wide / points)));
        }
        let block = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| done(unsafe { Retained::retain(image) }.map(Shot)));
        unsafe { self.web.takeSnapshotWithConfiguration_completionHandler(Some(&how), &block) };
    }
}

/// A picture that was taken.
#[derive(Clone)]
pub struct Shot(Retained<NSImage>);

impl Shot {
    /// Lays pictures over each other, the first at the bottom. All places are points of the result, which has `scale` pixels to a point.
    pub fn stack(layers: &[(Shot, Place)], width: f64, height: f64, scale: f64) -> Option<Vec<u8>> {
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                (width * scale).round() as isize,
                (height * scale).round() as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                0,
                0,
            )
        }?;
        rep.setSize(CGSize::new(width, height));
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        for (shot, at) in layers {
            let to = CGRect::new(CGPoint::new(at.x, height - at.y - at.height), CGSize::new(at.width, at.height));
            shot.0.drawInRect_fromRect_operation_fraction(to, CGRect::new(CGPoint::new(0., 0.), CGSize::new(0., 0.)), NSCompositingOperation::SourceOver, 1.);
        }
        context.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(png.to_vec())
    }

    fn encoded(&self, kind: NSBitmapImageFileType) -> Option<Vec<u8>> {
        let rep = NSBitmapImageRep::imageRepWithData(&*self.0.TIFFRepresentation()?)?;
        unsafe { rep.representationUsingType_properties(kind, &NSDictionary::new()) }.map(|d| d.to_vec())
    }

    pub fn png(&self) -> Option<Vec<u8>> {
        self.encoded(NSBitmapImageFileType::PNG)
    }

    /// Smaller, for a picture that is only seen for a moment.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        self.encoded(NSBitmapImageFileType::JPEG)
    }
}
