//! One page. The app's own pages come from a fixed list of files, and only they get a bridge to the app.
use super::{Layer, Main, page::Listener};
use crate::common::{Own, inside, part};
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSImage, NSView,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSNumber, NSObject, NSObjectProtocol, NSProcessInfo, NSString, NSURL, NSURLRequest, ns_string,
};
use objc2_web_kit::{
    WKContentWorld, WKDownload, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKScriptMessage, WKScriptMessageHandlerWithReply,
    WKURLSchemeHandler, WKURLSchemeTask, WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
    WKWebsiteDataStore,
};
use std::borrow::Cow;

/// The page waits for this answer. If it is dropped, the page gets an empty one.
pub struct Reply(Option<Way>);

/// WebKit waits for one call of this: with an answer, or with a reason why there is none.
type Way = RcBlock<dyn Fn(*mut AnyObject, *mut NSString)>;

impl Reply {
    pub(super) fn new(way: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>) -> Self {
        Self(Some(way.copy()))
    }

    pub fn send(mut self, text: &str) {
        if let Some(done) = self.0.take() {
            done.call((Retained::as_ptr(&NSString::from_str(text)).cast_mut().cast(), std::ptr::null_mut()));
        }
    }

    /// The page's promise fails with this reason.
    pub fn refuse(mut self, why: &str) {
        if let Some(done) = self.0.take() {
            done.call((std::ptr::null_mut(), Retained::as_ptr(&NSString::from_str(why)).cast_mut()));
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(done) = self.0.take() {
            done.call((Retained::as_ptr(&NSString::from_str("")).cast_mut().cast(), std::ptr::null_mut()));
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
    struct Desk;

    unsafe impl NSObjectProtocol for Desk {}

    unsafe impl WKURLSchemeHandler for Desk {
        #[unsafe(method(webView:startURLSchemeTask:))]
        unsafe fn start(&self, _: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            unsafe { self.answer(task) };
        }

        // Every answer is given at once, so there is nothing to stop.
        #[unsafe(method(webView:stopURLSchemeTask:))]
        unsafe fn stop(&self, _: &WKWebView, _: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }

    unsafe impl WKNavigationDelegate for Desk {
        // One of our pages never goes elsewhere.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        unsafe fn may_go(&self, _: &WKWebView, action: &WKNavigationAction, decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            let url = unsafe { action.request() }.URL();
            let is = |part: Option<Retained<NSString>>, want: &str| part.is_some_and(|p| p.to_string() == want);
            let top = unsafe { action.targetFrame() }.is_none_or(|f| unsafe { f.isMainFrame() });
            let own = self.ivars();
            let host = if top { Some(own.host) } else { own.frame.as_ref().map(|f| f.0) };
            let ours = url.is_some_and(|u| is(u.scheme(), "app") && host.is_some_and(|h| is(u.host(), h)));
            decide.call((if ours { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        }
    }

    unsafe impl WKScriptMessageHandlerWithReply for Desk {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        unsafe fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage, done: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>) {
            let reply = Reply::new(done);
            // It counts only when it comes from the main frame, still showing the page we put there.
            let frame = unsafe { message.frameInfo() };
            let origin = unsafe { frame.securityOrigin() };
            let ours = unsafe { frame.isMainFrame() && origin.protocol().to_string() == "app" && origin.host().to_string() == self.ivars().host };
            if !ours {
                return;
            }
            if let Ok(text) = unsafe { message.body() }.downcast::<NSString>() {
                (self.ivars().heard)(text.to_string(), reply);
            }
        }
    }
);

impl Desk {
    fn new(main: Main, own: Own) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(own);
        unsafe { msg_send![super(this), init] }
    }

    unsafe fn answer(&self, task: &ProtocolObject<dyn WKURLSchemeTask>) {
        let request = unsafe { task.request() };
        let Some(url) = request.URL() else { return };
        let text = |s: Option<Retained<NSString>>| s.map(|s| s.to_string()).unwrap_or_default();
        let (host, path, own) = (text(url.host()), text(url.path()), self.ivars());
        let path = path.trim_start_matches('/');
        let file = match (text(request.HTTPMethod()) == "GET", host == own.host) {
            (false, _) => None,
            (true, true) => (own.files)(path),
            (true, false) => match &own.frame {
                Some((framed, files)) if host == *framed => files(path),
                _ => own.beside.as_ref().and_then(|f| f(&host, path)).filter(|f| f.kind.starts_with("image/")),
            },
        };
        let (mut code, kind, bytes) = match file {
            Some(f) => (200, f.kind, f.bytes),
            None => (404, "text/plain", Cow::Borrowed(&[][..])),
        };
        let mut fields = vec![
            ("Content-Type", format!("{kind}; charset=utf-8")),
            ("X-Content-Type-Options", "nosniff".into()),
            ("Cache-Control", "no-store".into()),
            ("Content-Security-Policy", inside(kind).into()),
            ("Accept-Ranges", "bytes".into()),
        ];
        // Players ask for the first bytes, and then for wherever you wind to.
        let range = request.valueForHTTPHeaderField(ns_string!("Range")).and_then(|r| part(&r.to_string(), bytes.len()));
        let bytes = match range {
            Some((from, to)) => {
                code = 206;
                fields.push(("Content-Range", format!("bytes {from}-{}/{}", to - 1, bytes.len())));
                &bytes[from..to]
            }
            None => &bytes,
        };
        fields.push(("Content-Length", bytes.len().to_string()));
        let fields: Vec<_> = fields.iter().map(|(k, v)| (NSString::from_str(k), NSString::from_str(v))).collect();
        let fields =
            NSDictionary::from_retained_objects(&fields.iter().map(|f| &*f.0).collect::<Vec<_>>(), &fields.iter().map(|f| f.1.clone()).collect::<Vec<_>>());
        let Some(head) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
            NSHTTPURLResponse::alloc(),
            &url,
            code,
            Some(ns_string!("HTTP/1.1")),
            Some(&fields),
        ) else {
            return;
        };
        unsafe {
            task.didReceiveResponse(&head);
            task.didReceiveData(&NSData::with_bytes(bytes));
            task.didFinish();
        }
    }
}

pub struct View {
    pub(super) web: Retained<WKWebView>,
    pub(super) listener: Option<Retained<Listener>>,
    /// Holds the page, so that the docked developer tools share its place and not the window's.
    outer: Retained<NSView>,
}

impl View {
    /// One of the app's own pages. It never touches the network and keeps nothing.
    pub fn own(main: Main, own: Own) -> Self {
        Self::own_on(main, own, blank)
    }

    /// The same, in a web view of a special kind.
    pub(super) fn own_on(main: Main, own: Own, web: impl Fn(Main, &WKWebViewConfiguration) -> Retained<WKWebView>) -> Self {
        let host = own.host;
        let script = own.script.clone();
        let desk = Desk::new(main, own);
        let config = unsafe { WKWebViewConfiguration::new(main) };
        unsafe {
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
            config.setURLSchemeHandler_forURLScheme(Some(ProtocolObject::from_ref(&*desk)), ns_string!("app"));
            let talk = config.userContentController();
            talk.addScriptMessageHandlerWithReply_contentWorld_name(ProtocolObject::from_ref(&*desk), &WKContentWorld::pageWorld(main), ns_string!("app"));
            talk.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                WKUserScript::alloc(main),
                &NSString::from_str(&script),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
            ));
        }
        let view = Self::around(main, web(main, &config));
        // The page's settings keep `desk`, so it lives as long as the page.
        unsafe { view.web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*desk))) };
        view.see_through();
        view.load(&format!("app://{host}/index.html"));
        view
    }

    pub(super) fn with(main: Main, config: &WKWebViewConfiguration) -> Self {
        let view = Self::around(main, blank(main, config));
        view.ground(1.);
        view
    }

    pub(super) fn around(main: Main, web: Retained<WKWebView>) -> Self {
        let outer = NSView::initWithFrame(NSView::alloc(main), web.frame());
        web.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        outer.addSubview(&web);
        Self { web, listener: None, outer }
    }

    /// What is behind a page that has not drawn anything yet, from black (0) to white (1). WebKit's own is dark when the Mac is.
    pub(super) fn ground(&self, bright: f64) {
        if self.web.respondsToSelector(sel!(_setBackgroundColor:)) {
            let colour = NSColor::colorWithSRGBRed_green_blue_alpha(bright, bright, bright, 1.);
            let _: () = unsafe { msg_send![&*self.web, _setBackgroundColor: &*colour] };
        }
    }

    fn see_through(&self) {
        let no = NSNumber::new_bool(false);
        let _: () = unsafe { msg_send![&*self.web, setValue: &*no, forKey: ns_string!("drawsBackground")] };
    }

    pub fn load(&self, address: &str) {
        // WebKit connects before it asks whether it may go there, so this cannot wait for the question.
        if self.listener.as_ref().is_some_and(|l| l.stops(address)) {
            return;
        }
        if let Some(listener) = &self.listener {
            listener.sends(address);
        }
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) {
            unsafe { self.web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        }
    }

    /// Saves what is at an address, the way the page itself would. It is told as `Said::File`.
    pub fn save(&self, address: &str) {
        let Some((url, listener)) = NSURL::URLWithString(&NSString::from_str(address)).zip(self.listener.clone()) else { return };
        let block = RcBlock::new(move |download: std::ptr::NonNull<WKDownload>| listener.carry(unsafe { download.as_ref() }));
        unsafe { self.web.startDownloadUsingRequest_completionHandler(&NSURLRequest::requestWithURL(&url), &block) };
    }

    /// The processes that work for this view, for measuring: its page, drawing, and the network. 0 for one that does not run.
    pub fn processes(&self) -> [i32; 3] {
        [sel!(_webProcessIdentifier), sel!(_gpuProcessIdentifier), sel!(_networkProcessIdentifier)].map(|s| {
            let who: &AnyObject = if s == sel!(_networkProcessIdentifier) {
                unsafe { &*Retained::as_ptr(&self.web.configuration().websiteDataStore()).cast::<AnyObject>() }
            } else {
                &self.web
            };
            if self.answers(who, s) { unsafe { objc2::runtime::MessageReceiver::send_message(who, s, ()) } } else { 0 }
        })
    }

    fn answers(&self, who: &AnyObject, what: objc2::runtime::Sel) -> bool {
        who.class().instance_method(what).is_some()
    }

    /// Runs a script and does not wait for it.
    pub fn script(&self, text: &str) {
        unsafe { self.web.evaluateJavaScript_completionHandler(&NSString::from_str(text), None) };
    }

    /// Runs a script and gives its result as JSON, or why it failed. The script must end in a value.
    pub fn ask(&self, text: &str, done: impl Fn(Result<String, String>) + 'static) {
        ask(&self.web, text, done);
    }

    /// Lets the page run and draw at full speed though its window is covered or out of sight.
    pub fn awake(&self, yes: bool) {
        if self.web.respondsToSelector(sel!(_setWindowOcclusionDetectionEnabled:)) {
            let _: () = unsafe { msg_send![&*self.web, _setWindowOcclusionDetectionEnabled: !yes] };
        }
    }

    /// Makes the page bigger or smaller by this factor, or gives it its own size back.
    pub fn zoom(&self, by: Option<f64>) {
        let now = unsafe { self.web.pageZoom() };
        unsafe { self.web.setPageZoom(by.map_or(1., |f| (now * f).clamp(0.25, 5.))) };
    }

    /// Presses a letter with the command key, for tests. As with a real key, the view with the keyboard hears it first and the menu gets what is left.
    pub fn shortcut(&self, main: Main, letter: &str) {
        let Some(window) = self.web.window() else { return };
        let text = NSString::from_str(letter);
        // The numbers of the keys on an American keyboard, from A to Z.
        const KEYS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
        let code = letter.bytes().next().and_then(|b| KEYS.get(usize::from(b.wrapping_sub(b'a')))).copied().unwrap_or(0);
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            CGPoint::new(0., 0.),
            NSEventModifierFlags::Command,
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            &text,
            &text,
            false,
            code,
        );
        if let Some(event) = event
            && !window.performKeyEquivalent(&event)
            && let Some(menu) = NSApplication::sharedApplication(main).mainMenu()
        {
            menu.performKeyEquivalent(&event);
        }
    }

    /// A PNG of what the page shows, also when it is hidden or covered.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        picture(&self.web, done);
    }
}

fn blank(main: Main, config: &WKWebViewConfiguration) -> Retained<WKWebView> {
    let area = CGRect::new(CGPoint::new(0., 0.), CGSize::new(800., 600.));
    unsafe { WKWebView::initWithFrame_configuration(WKWebView::alloc(main), area, config) }
}

pub(super) fn ask(web: &WKWebView, text: &str, done: impl Fn(Result<String, String>) + 'static) {
    let block = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        let value = unsafe { value.as_ref() }.and_then(|v| v.downcast_ref::<NSString>()).map(|s| s.to_string());
        let why = unsafe { error.as_ref() }.map(|e| {
            let more = e.userInfo().objectForKey(ns_string!("WKJavaScriptExceptionMessage")).and_then(|v| v.downcast::<NSString>().ok());
            more.map_or_else(|| e.localizedDescription().to_string(), |m| m.to_string())
        });
        done(value.ok_or_else(|| why.unwrap_or_else(|| "no answer".into())));
    });
    let text = NSString::from_str(&format!("JSON.stringify(({text})) ?? 'null'"));
    unsafe { web.evaluateJavaScript_completionHandler(&text, Some(&block)) };
}

pub(super) fn picture(web: &WKWebView, done: impl Fn(Option<Vec<u8>>) + 'static) {
    let block = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
        let png = unsafe { image.as_ref() }
            .and_then(|i| i.TIFFRepresentation())
            .and_then(|t| NSBitmapImageRep::imageRepWithData(&t))
            .and_then(|r| unsafe { r.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) });
        done(png.map(|p| p.to_vec()));
    });
    unsafe { web.takeSnapshotWithConfiguration_completionHandler(None, &block) };
}

impl Layer for View {
    fn outer(&self) -> &NSView {
        &self.outer
    }

    fn inner(&self) -> Option<Retained<NSView>> {
        Some(self.web.clone().into_super())
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.forget_touches();
        if let Some(listener) = self.listener.take() {
            listener.leave(&self.web);
        }
        self.outer.removeFromSuperview();
    }
}
