//! What a tool does in a page: it reads, clicks and types like a person, and takes a picture. And what a page writes to its console.
use super::{Layer, Main, View, page::Listener};
use crate::common::{Place, Said};
use block2::RcBlock;
use objc2::{
    AnyThread, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSImageCompressionFactor, NSView,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDictionary, NSError, NSNotFound, NSNumber, NSObject, NSObjectProtocol, NSProcessInfo, NSRange, NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKSnapshotConfiguration, WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
    WKWebView,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    ptr::NonNull,
    time::Instant,
};

const CONSOLE: &str = include_str!("../console.js");

/// The keys a tool may press: the Mac's number for each, and what it types.
const KEYS: [(&str, u16, &str); 13] = [
    ("Enter", 36, "\r"),
    ("Escape", 53, "\u{1b}"),
    ("Tab", 48, "\t"),
    ("Backspace", 51, "\u{7f}"),
    ("Space", 49, " "),
    ("PageUp", 116, "\u{f72c}"),
    ("PageDown", 121, "\u{f72d}"),
    ("End", 119, "\u{f72b}"),
    ("Home", 115, "\u{f729}"),
    ("ArrowLeft", 123, "\u{f702}"),
    ("ArrowUp", 126, "\u{f700}"),
    ("ArrowRight", 124, "\u{f703}"),
    ("ArrowDown", 125, "\u{f701}"),
];

/// The names of those keys.
pub fn keys() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|k| k.0)
}

thread_local! {
    static TOUCHED: RefCell<HashMap<usize, Instant>> = RefCell::default();
    static OWN: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
}

/// Our own world in every page. It is kept: WebKit forgets a world, and all that is in it, as soon as nobody holds it.
pub(super) fn own_world(main: Main) -> Retained<WKContentWorld> {
    OWN.with(|w| w.get_or_init(|| unsafe { WKContentWorld::worldWithName(ns_string!("own"), main) }).clone())
}

/// Remembers in which page the person last clicked or typed. What a tool does goes straight to the page, so it is never counted here.
pub(super) fn watch_touches(main: Main) {
    let block = RcBlock::new(move |event: NonNull<NSEvent>| {
        let e = unsafe { event.as_ref() };
        let at = e.window(main).and_then(|w| {
            if e.r#type() == NSEventType::KeyDown {
                w.firstResponder().and_then(|r| r.downcast::<NSView>().ok())
            } else {
                w.contentView().and_then(|v| v.hitTest(e.locationInWindow()))
            }
        });
        let mut at = at;
        while let Some(view) = at {
            if let Some(web) = view.downcast_ref::<WKWebView>() {
                TOUCHED.with_borrow_mut(|t| t.insert(std::ptr::from_ref(web) as usize, Instant::now()));
                break;
            }
            at = unsafe { view.superview() };
        }
        event.as_ptr()
    });
    let mask = NSEventMask::KeyDown | NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let _ = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };
}

define_class!(
    /// Hears what the script in `console.js` reports.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    pub(super) struct Ear;

    unsafe impl NSObjectProtocol for Ear {}

    unsafe impl WKScriptMessageHandler for Ear {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            let Ok(text) = unsafe { message.body() }.downcast::<NSString>() else { return };
            // Windows that a page opens share this, so the message has to say which page it is from.
            let Some(listener) = unsafe { message.webView() }.and_then(|w| unsafe { w.navigationDelegate() }) else { return };
            if let Some(listener) = AsRef::<AnyObject>::as_ref(&*listener).downcast_ref::<Listener>() {
                let text = text.to_string();
                let (level, words) = text.split_once(' ').unwrap_or(("error", &text));
                listener.tell(Said::Log { bad: level != "warning", text: words.into() });
            }
        }
    }
);

/// From now on pages made with this tell of their errors and warnings. WebKit itself tells nobody but its own developer tools.
pub(super) fn listen(main: Main, control: &WKUserContentController) {
    let ear: Retained<Ear> = unsafe { msg_send![super(Ear::alloc(main).set_ivars(())), init] };
    unsafe { control.addScriptMessageHandler_name(ProtocolObject::from_ref(&*ear), ns_string!("log")) };
    tells(main, control);
}

/// Only the script of the above, for when all scripts were taken away.
pub(super) fn tells(main: Main, control: &WKUserContentController) {
    unsafe {
        control.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(main),
            &NSString::from_str(CONSOLE),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        ));
    }
}

impl View {
    /// Runs the body of an async function in the page and gives the text it returns, or why it failed. In our own world the page sees nothing of it and cannot change
    /// what it finds there. Only what the page itself has to say, such as the names of its components, needs the page's world; that is to be trusted as little as the page.
    pub fn run(&self, own: bool, body: &str, done: impl Fn(Result<String, String>) + 'static) {
        let main = self.web.mtm();
        let world = if own { own_world(main) } else { unsafe { WKContentWorld::pageWorld(main) } };
        let block = RcBlock::new(move |got: *mut AnyObject, error: *mut NSError| {
            let got = unsafe { got.as_ref() }.and_then(|g| g.downcast_ref::<NSString>()).map(|s| s.to_string());
            done(got.ok_or_else(|| unsafe { error.as_ref() }.map_or_else(|| "no answer".into(), |e| e.localizedDescription().to_string())));
        });
        unsafe { self.web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(&NSString::from_str(body), None, None, &world, Some(&block)) };
    }

    /// When the person last clicked or typed in this page.
    pub fn touched(&self) -> Option<Instant> {
        TOUCHED.with_borrow(|t| t.get(&(Retained::as_ptr(&self.web) as usize)).copied())
    }

    pub(super) fn web(&self) -> Retained<WKWebView> {
        self.web.clone()
    }

    pub(super) fn forget_touches(&self) {
        // When the app ends, the list may be gone before the last page is.
        let _ = TOUCHED.try_with(|t| t.borrow_mut().remove(&(Retained::as_ptr(&self.web) as usize)));
    }

    /// How much bigger than itself the page is shown.
    pub fn zoomed(&self) -> f64 {
        unsafe { self.web.pageZoom() }
    }

    /// Where it is in the window.
    pub fn place(&self) -> Place {
        let f = self.outer().frame();
        Place { x: f.origin.x, y: f.origin.y, width: f.size.width, height: f.size.height }
    }

    /// Clicks there, in the page's own pixels. For the page it is a click like any other.
    pub fn press(&self, x: f64, y: f64) {
        let Some(window) = self.web.window() else { return };
        let zoom = self.zoomed();
        let at = self.web.convertPoint_toView(CGPoint::new(x * zoom, y * zoom), None);
        for (kind, count) in [(NSEventType::MouseMoved, 0), (NSEventType::LeftMouseDown, 1), (NSEventType::LeftMouseUp, 1)] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                at,
                NSEventModifierFlags::empty(),
                NSProcessInfo::processInfo().systemUptime(),
                window.windowNumber(),
                None,
                0,
                count,
                if count > 0 { 1. } else { 0. },
            );
            let Some(event) = event else { return };
            match kind {
                NSEventType::MouseMoved => self.web.mouseMoved(&event),
                NSEventType::LeftMouseDown => self.web.mouseDown(&event),
                _ => self.web.mouseUp(&event),
            }
        }
    }

    /// Puts text where the cursor is, or in place of what is selected.
    pub fn insert(&self, text: &str) {
        let nowhere = NSRange::new(NSNotFound as usize, 0);
        let _: () = unsafe { msg_send![&*self.web, insertText: &*NSString::from_str(text), replacementRange: nowhere] };
    }

    /// Presses one of the `keys`. False if there is none with that name.
    pub fn key(&self, name: &str) -> bool {
        let Some((_, code, text)) = KEYS.iter().find(|k| k.0 == name) else { return false };
        let Some(window) = self.web.window() else { return false };
        let text = NSString::from_str(text);
        let flags = if name.starts_with("Arrow") {
            NSEventModifierFlags::NumericPad | NSEventModifierFlags::Function
        } else if matches!(name, "Home" | "End" | "PageUp" | "PageDown") {
            NSEventModifierFlags::Function
        } else {
            NSEventModifierFlags::empty()
        };
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event =
                NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind,
                    CGPoint::new(0., 0.),
                    flags,
                    NSProcessInfo::processInfo().systemUptime(),
                    window.windowNumber(),
                    None,
                    &text,
                    &text,
                    false,
                    *code,
                );
            let Some(event) = event else { return false };
            if kind == NSEventType::KeyDown { self.web.keyDown(&event) } else { self.web.keyUp(&event) }
        }
        true
    }

    /// A JPEG of the page, or of a part of it, at most this many pixels wide. `quality` goes from 0 to 1.
    pub fn jpeg(&self, part: Option<Place>, most: f64, quality: f64, done: impl Fn(Option<Vec<u8>>) + 'static) {
        let config = unsafe { WKSnapshotConfiguration::new(self.web.mtm()) };
        let scale = self.web.window().map_or(1., |w| w.backingScaleFactor());
        let mut width = self.web.bounds().size.width;
        if let Some(p) = part {
            width = p.width;
            unsafe { config.setRect(CGRect::new(CGPoint::new(p.x, p.y), CGSize::new(p.width, p.height))) };
        }
        unsafe { config.setSnapshotWidth(Some(&NSNumber::new_f64(width.min(most / scale)))) };
        let block = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            let how = NSDictionary::from_slices(&[unsafe { NSImageCompressionFactor }], &[AsRef::<AnyObject>::as_ref(&*NSNumber::new_f64(quality))]);
            let jpeg = unsafe { image.as_ref() }
                .and_then(|i| i.TIFFRepresentation())
                .and_then(|t| NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &t))
                .and_then(|r| unsafe { r.representationUsingType_properties(NSBitmapImageFileType::JPEG, &how) });
            done(jpeg.map(|p| p.to_vec()));
        });
        unsafe { self.web.takeSnapshotWithConfiguration_completionHandler(Some(&config), &block) };
    }
}
