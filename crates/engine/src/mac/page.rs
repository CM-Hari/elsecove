//! A website, and what it tells the app about itself.
use super::{Main, Reply, View, dialog, ears, files, menu::build, own, run::soon};
use crate::common::{Item, May, NO_CALLS, No, Question, SECURE, SMALL, Said, Site, Trip, here_host};
use crate::rules;
use block2::{DynBlock, RcBlock};
use objc2::{
    ClassType, DefinedClass, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem, NSUserInterfaceItemIdentification};
use objc2_foundation::{
    NSArray, NSBundle, NSData, NSDataBase64EncodingOptions, NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueObservingOptions, NSNumber, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSString, NSURL, NSURLAuthenticationChallenge, NSURLCredential,
    NSURLSessionAuthChallengeDisposition, ns_string,
};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKContentWorld, WKDownload, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType, WKOpenPanelParameters,
    WKPermissionDecision, WKPreferences, WKSecurityOrigin, WKUIDelegate, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::Path,
    rc::Rc,
};

/// Blocks what WebKit would send around the proxy: https and WebSockets to this Mac.
#[derive(Clone)]
pub struct Fence(Retained<WKContentRuleList>);

impl Fence {
    /// Prepares the rules. WebKit keeps them in this folder.
    pub fn build(main: Main, folder: &Path, done: impl Fn(Result<Fence, String>) + 'static) {
        Self::compile(main, folder, "fence", &rules::fence(), done);
    }

    /// The rules for your own spaces. `direct`: for pages that do not go through a proxy.
    pub fn own(main: Main, folder: &Path, direct: bool, done: impl Fn(Result<Fence, String>) + 'static) {
        let name = if direct { "direct" } else { "own" };
        let (done, place) = (Rc::new(done), folder.to_path_buf());
        Self::compile(main, folder, name, &rules::own(direct, true), move |fence| match fence {
            Ok(fence) => done(Ok(fence)),
            // An older WebKit knows only the whole page.
            Err(_) => {
                let done = done.clone();
                Self::compile(main, &place, name, &rules::own(direct, false), move |fence| done(fence));
            }
        });
    }

    fn compile(main: Main, folder: &Path, name: &str, rules: &[String], done: impl Fn(Result<Fence, String>) + 'static) {
        let place = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true);
        let Some(store) = (unsafe { WKContentRuleListStore::storeWithURL(Some(&place), main) }) else { return done(Err("no place for the rules".into())) };
        let block = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
            let list = unsafe { Retained::retain(list) };
            done(list.map(Fence).ok_or_else(|| unsafe { error.as_ref() }.map_or_else(|| "no rules".into(), |e| e.localizedDescription().to_string())));
        });
        let (name, text) = (NSString::from_str(name), NSString::from_str(&format!("[{}]", rules.join(","))));
        unsafe { store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&name), Some(&text), Some(&block)) };
    }
}

/// This Mac under any of its names.
fn here(address: &NSURL) -> bool {
    address.host().is_some_and(|h| here_host(&h.to_string()))
}

/// What the person clicked with the other mouse button.
pub struct Touched {
    pub link: String,
    pub field: bool,
    pub text: String,
    web: Retained<WKWebView>,
    inspect: Option<Retained<NSMenuItem>>,
    answer: RcBlock<dyn Fn(*mut NSMenu)>,
}

impl Touched {
    /// Opens a menu there.
    pub fn show(self, main: Main, items: Vec<Item>) {
        self.answer.call((Retained::as_ptr(&build(main, "", items)).cast_mut(),));
    }

    /// Shows the place in the developer tools. Works while no other menu has been opened on the page.
    pub fn inspect(&self) -> Option<impl Fn(Main) + use<>> {
        let (item, web) = (self.inspect.clone()?, self.web.clone());
        Some(move |main: Main| {
            let _ = &web;
            if let Some(action) = item.action() {
                unsafe { NSApplication::sharedApplication(main).sendAction_to_from(action, item.target().as_deref(), Some(&item)) };
            }
        })
    }
}

/// What pages find in today's Safari, though this app says it was made with an older SDK. See docs/decisions/0002-localhost-through-the-proxy.md.
const MODERN: [(&str, bool); 3] = [("TrustedTypesEnabled", true), ("MutationEventsEnabled", false), ("FontFaceSetConstructorEnabled", false)];
/// What connects around the proxy. The second one is newer, and also reaches this Mac's own localhost.
const CALLS: &str = "PeerConnectionEnabled";
const DIRECT: &str = "WebTransportEnabled";
const WATCHED: [&str; 5] = ["title", "URL", "loading", "canGoBack", "canGoForward"];

/// WebKit's own numbers: no matter the case, on past the end, all of them marked, the one in front counted.
const FIND: usize = 1 | 1 << 4 | 1 << 6 | 1 << 7 | 1 << 9;
const BACK: usize = 1 << 3;

pub(super) type Hear = Rc<dyn Fn(Said)>;

pub(super) struct Ivars {
    said: RefCell<Hear>,
    mark: Option<(String, String)>,
    may: May,
    /// The address the app itself is opening. It needs no permission.
    typed: RefCell<String>,
    /// The host of the last address that was let through and has not come yet. A redirect is asked for by that one.
    hop: RefCell<String>,
    icons: Cell<usize>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub(super) struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    impl Listener {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observed(&self, _: Option<&NSString>, _: Option<&AnyObject>, _: Option<&AnyObject>, _: *mut c_void) {
            self.tell(Said::Changed);
        }
    }

    unsafe impl WKNavigationDelegate for Listener {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        unsafe fn may_go(&self, _: &WKWebView, action: &WKNavigationAction, decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            let address = unsafe { action.request() }.URL();
            let main = unsafe { action.targetFrame() }.is_none_or(|f| unsafe { f.isMainFrame() });
            if address.as_deref().is_some_and(|a| self.around(a)) {
                decide.call((WKNavigationActionPolicy::Cancel,));
                if main {
                    self.refuse(address.as_deref(), SECURE);
                }
                return;
            }
            if !main && self.judge(action, &text(address.as_deref()), false, true).is_err() {
                return decide.call((WKNavigationActionPolicy::Cancel,));
            }
            // A new window is asked about where it is made.
            if main && unsafe { action.targetFrame() }.is_some() {
                let address = text(address.as_deref());
                if let Err((why, by)) = self.judge(action, &address, false, false) {
                    decide.call((WKNavigationActionPolicy::Cancel,));
                    return self.tell(Said::Wants { address, by, fresh: false, why });
                }
                self.tell(Said::Going { address });
            }
            decide.call((if unsafe { action.shouldPerformDownload() } { WKNavigationActionPolicy::Download } else { WKNavigationActionPolicy::Allow },));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        unsafe fn link_saves(&self, _: &WKWebView, _: &WKNavigationAction, download: &WKDownload) {
            self.carry(download);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        unsafe fn answer_saves(&self, _: &WKWebView, _: &WKNavigationResponse, download: &WKDownload) {
            self.carry(download);
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        unsafe fn may_show(&self, _: &WKWebView, answer: &WKNavigationResponse, decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>) {
            let response = unsafe { answer.response() };
            let address = response.URL();
            let marked = self.ivars().mark.as_ref().is_none_or(|(header, value)| {
                !address.as_deref().is_some_and(here)
                    || response.downcast_ref::<NSHTTPURLResponse>().and_then(|r| r.valueForHTTPHeaderField(&NSString::from_str(header))).is_some_and(|v| v.to_string() == *value)
            });
            // A file that the site itself wants to have saved comes with this word.
            let saved = response.downcast_ref::<NSHTTPURLResponse>().and_then(|r| r.valueForHTTPHeaderField(ns_string!("Content-Disposition")));
            let saved = saved.is_some_and(|v| v.to_string().trim_start().to_ascii_lowercase().starts_with("attachment"));
            decide.call((match (marked, saved || !unsafe { answer.canShowMIMEType() }) {
                (false, _) => WKNavigationResponsePolicy::Cancel,
                (true, true) => WKNavigationResponsePolicy::Download,
                (true, false) => WKNavigationResponsePolicy::Allow,
            },));
            if !marked && unsafe { answer.isForMainFrame() } {
                self.refuse(address.as_deref(), "This page did not come from the server, so it was not opened.");
            }
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        unsafe fn challenged(&self, _: &WKWebView, asked: &NSURLAuthenticationChallenge, done: &DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>) {
            // On a server's pages "this Mac" would be the wrong one.
            match own::accepted(asked).filter(|_| self.ivars().mark.is_none()) {
                Some(yes) => done.call((NSURLSessionAuthChallengeDisposition::UseCredential, Retained::as_ptr(&yes).cast_mut())),
                None => done.call((NSURLSessionAuthChallengeDisposition::PerformDefaultHandling, std::ptr::null_mut())),
            }
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        unsafe fn came(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            self.ivars().icons.set(0);
            self.tell(Said::Came);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        unsafe fn finished(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            self.tell(Said::Finished);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        unsafe fn not_opened(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.failed(error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        unsafe fn broke_off(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.failed(error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        unsafe fn crashed(&self, _: &WKWebView) {
            self.tell(Said::Crashed);
        }
    }

    unsafe impl WKUIDelegate for Listener {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        unsafe fn window(&self, _: &WKWebView, config: &WKWebViewConfiguration, action: &WKNavigationAction, _: &WKWindowFeatures) -> Option<Retained<WKWebView>> {
            let address = text(unsafe { action.request() }.URL().as_deref());
            let judged = self.judge(action, &address, true, false);
            judged.map_err(|(why, by)| self.tell(Said::Wants { address: address.clone(), by, fresh: true, why })).ok().map(|()| self.another(config, address))
        }

        #[unsafe(method(webViewDidClose:))]
        unsafe fn closed(&self, _: &WKWebView) {
            self.tell(Said::Closed);
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        unsafe fn alert(&self, web: &WKWebView, words: &NSString, frame: &WKFrameInfo, done: &DynBlock<dyn Fn()>) {
            let (done, q) = (done.copy(), words.to_string());
            self.question(web, frame, &q, &["OK"], None, move |_, _| done.call(()));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        unsafe fn confirm(&self, web: &WKWebView, words: &NSString, frame: &WKFrameInfo, done: &DynBlock<dyn Fn(Bool)>) {
            let (done, q) = (done.copy(), words.to_string());
            self.question(web, frame, &q, &["OK", "Cancel"], None, move |n, _| done.call((Bool::new(n == 0),)));
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        unsafe fn prompt(&self, web: &WKWebView, words: &NSString, usual: Option<&NSString>, frame: &WKFrameInfo, done: &DynBlock<dyn Fn(*mut NSString)>) {
            let (done, q, usual) = (done.copy(), words.to_string(), usual.map(|s| s.to_string()).unwrap_or_default());
            self.question(web, frame, &q, &["OK", "Cancel"], Some(&usual), move |n, text| {
                let text = NSString::from_str(&text);
                done.call((if n == 0 { Retained::as_ptr(&text).cast_mut() } else { std::ptr::null_mut() },));
            });
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        unsafe fn files(&self, web: &WKWebView, how: &WKOpenPanelParameters, _: &WKFrameInfo, done: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>) {
            let done = done.copy();
            let (many, folders) = unsafe { (how.allowsMultipleSelection(), how.allowsDirectories()) };
            dialog::files(self.mtm(), web.window(), many, folders, move |files| {
                done.call((files.as_ref().map_or(std::ptr::null_mut(), |f| Retained::as_ptr(f).cast_mut()),));
            });
        }

        /// Pages get no camera and no microphone, as in the original.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        unsafe fn camera(&self, _: &WKWebView, _: &WKSecurityOrigin, _: &WKFrameInfo, _: WKMediaCaptureType, done: &DynBlock<dyn Fn(WKPermissionDecision)>) {
            done.call((WKPermissionDecision::Deny,));
        }
    }

    // Calls that WebKit makes only if they are there. They are not public, so nothing breaks when one of them goes away, except what it is for.
    impl Listener {
        #[unsafe(method(_webView:getContextMenuFromProposedMenu:forElement:userInfo:completionHandler:))]
        fn menu(&self, web: &WKWebView, usual: Option<&NSMenu>, element: &AnyObject, _: Option<&AnyObject>, done: &DynBlock<dyn Fn(*mut NSMenu)>) {
            let hit: Option<Retained<AnyObject>> = ask_for(element, sel!(hitTestResult));
            let link: Option<Retained<NSURL>> = hit.as_deref().and_then(|h| ask_for(h, sel!(absoluteLinkURL)));
            let field = hit.as_deref().is_some_and(|h| h.class().responds_to(sel!(isContentEditable)) && unsafe { msg_send![h, isContentEditable] });
            let inspect = usual.and_then(|m| m.itemArray().iter().find(|i| i.identifier().is_some_and(|n| n.to_string() == "WKMenuItemIdentifierInspectElement")));
            let touched = Touched { link: text(link.as_deref()), field, text: String::new(), web: web.retain(), inspect, answer: done.copy() };
            if !web.respondsToSelector(sel!(getSelectedText:)) {
                return self.tell(Said::Menu(touched));
            }
            let (this, touched) = (self.retain(), Cell::new(Some(touched)));
            let block = RcBlock::new(move |chosen: *mut NSString| {
                if let Some(mut touched) = touched.take() {
                    touched.text = unsafe { chosen.as_ref() }.map(|s| s.to_string()).unwrap_or_default();
                    this.tell(Said::Menu(touched));
                }
            });
            let _: () = unsafe { msg_send![web, getSelectedText: &*block] };
        }

        #[unsafe(method(_webView:didFindMatches:forString:withMatchIndex:))]
        fn found(&self, _: &WKWebView, of: usize, _: &NSString, at: isize) {
            self.tell(Said::Found { at: usize::try_from(at).map_or(0, |n| n + 1), of });
        }

        #[unsafe(method(_webView:didFailToFindString:))]
        fn not_found(&self, _: &WKWebView, _: &NSString) {
            self.tell(Said::Found { at: 0, of: 0 });
        }

        #[unsafe(method(webView:shouldLoadIconWithParameters:completionHandler:))]
        fn icon(&self, _: &WKWebView, icon: &AnyObject, done: &DynBlock<dyn Fn(*mut DynBlock<dyn Fn(*mut NSData)>)>) {
            // 0 is the small one that belongs in a tab. The others are pictures for a phone's home screen.
            let small = unsafe { let kind: isize = msg_send![icon, iconType]; kind == 0 };
            let nth = self.ivars().icons.get();
            if !small || nth >= 3 {
                return done.call((std::ptr::null_mut(),));
            }
            self.ivars().icons.set(nth + 1);
            let this = self.retain();
            let block = RcBlock::new(move |data: *mut NSData| {
                if let Some(data) = unsafe { data.as_ref() }.filter(|d| d.length() > 0 && d.length() < 200_000) {
                    this.tell(Said::Icon { nth, bytes: data.to_vec() });
                }
            });
            done.call((RcBlock::as_ptr(&block),));
        }
    }
);

/// A getter that may not exist any more.
fn ask_for<T: Message>(of: &AnyObject, getter: Sel) -> Option<Retained<T>> {
    if !of.class().responds_to(getter) {
        return None;
    }
    let got: *mut T = unsafe { objc2::runtime::MessageReceiver::send_message(of, getter, ()) };
    unsafe { Retained::retain(got) }
}

fn text(address: Option<&NSURL>) -> String {
    address.and_then(NSURL::absoluteString).map(|s| s.to_string()).unwrap_or_default()
}

fn host(address: &str) -> String {
    let url = NSURL::URLWithString(&NSString::from_str(address));
    url.and_then(|u| u.host()).map(|h| h.to_string().trim_matches(['[', ']']).to_ascii_lowercase()).unwrap_or_default()
}

impl Listener {
    fn new(main: Main, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    pub(super) fn tell(&self, what: Said) {
        let this = self.retain();
        soon(self.mtm(), move |_| {
            let said = this.ivars().said.borrow().clone();
            said(what);
        });
    }

    pub(super) fn told(&self, text: String, reply: Reply) {
        self.tell(Said::Told { text, reply });
    }

    /// From now on `said` hears what this page tells.
    pub(super) fn hear(&self, said: Hear) {
        self.ivars().said.replace(said);
    }

    /// The app itself opens this address.
    pub(super) fn sends(&self, address: &str) {
        address.clone_into(&mut self.ivars().typed.borrow_mut());
    }

    /// WebKit wants the page now and tells it to open the address itself. Whoever hears `Window` says who listens to it from then on.
    fn another(&self, config: &WKWebViewConfiguration, address: String) -> Retained<WKWebView> {
        let mine = self.ivars();
        let view = View::wired(self.mtm(), config, Rc::new(|_| {}), mine.mark.clone(), mine.may.clone());
        let web = view.web.clone();
        if let Some(listener) = &view.listener {
            listener.sends(&address);
        }
        self.tell(Said::Window(view));
        web
    }

    fn judge(&self, action: &WKNavigationAction, address: &str, window: bool, frame: bool) -> Result<(), (No, String)> {
        let mine = self.ivars();
        let is = |s: Sel| action.respondsToSelector(s) && unsafe { objc2::runtime::MessageReceiver::send_message::<_, Bool>(action, s, ()) }.as_bool();
        let redirect = is(sel!(_isRedirect));
        let sent = !window && !frame && !redirect && same(&mine.typed.take(), address);
        // The person's own way through the pages that have been here before.
        let again = matches!(unsafe { action.navigationType() }, WKNavigationType::BackForward | WKNavigationType::Reload | WKNavigationType::FormResubmitted);
        let from = unsafe { action.sourceFrame() };
        let by = if redirect && !frame {
            mine.hop.borrow().clone()
        } else {
            from.as_ref().map(|f| unsafe { f.securityOrigin().host() }.to_string()).unwrap_or_default()
        };
        let by = if by.is_empty() {
            from.and_then(|f| unsafe { f.webView() }).and_then(|w| unsafe { w.URL() }).map(|u| host(&text(Some(&u)))).unwrap_or_default()
        } else {
            by
        };
        let get = unsafe { action.request() }.HTTPMethod().is_none_or(|m| m.to_string() == "GET");
        let trip =
            Trip { address, by: &by, window, clicked: is(sel!(_isUserInitiated)), sent, again: again && !redirect, next: redirect && !frame, frame, get };
        let answer = (mine.may)(&trip);
        if answer.is_ok() && !window && !frame {
            mine.hop.replace(host(address));
        }
        answer.map_err(|no| (no, by))
    }

    pub(super) fn carry(&self, download: &WKDownload) {
        let this = self.retain();
        files::carry(
            self.mtm(),
            download,
            Rc::new(move |what| {
                let said = this.ivars().said.borrow().clone();
                said(Said::File(what));
            }),
        );
    }

    fn question(&self, web: &WKWebView, frame: &WKFrameInfo, words: &str, buttons: &[&str], field: Option<&str>, done: impl Fn(usize, String) + 'static) {
        let from = unsafe { frame.securityOrigin().host() }.to_string();
        let who = if from.is_empty() { "This page says".into() } else { format!("{from} says") };
        let q = Question { text: &who, detail: words, buttons, usual: 0, escape: buttons.len() - 1, warning: false };
        dialog::asked(self.mtm(), web.window(), &q, field, done);
    }

    /// WebKit would open this address on this Mac, though the page belongs to a server.
    fn around(&self, address: &NSURL) -> bool {
        self.ivars().mark.is_some() && here(address) && address.scheme().is_some_and(|s| s.to_string().eq_ignore_ascii_case("https"))
    }

    /// Refuses an address before anything connects. True when it did.
    pub(super) fn stops(&self, address: &str) -> bool {
        let address = NSURL::URLWithString(&NSString::from_str(address));
        let stop = address.as_deref().is_some_and(|a| self.around(a));
        if stop {
            self.refuse(address.as_deref(), SECURE);
        }
        stop
    }

    fn refuse(&self, address: Option<&NSURL>, why: &str) {
        let address = address.and_then(NSURL::absoluteString).map(|s| s.to_string()).unwrap_or_default();
        self.tell(Said::Failed { address, code: 0, words: why.into() });
    }

    fn failed(&self, error: &NSError) {
        // Stopped on purpose, or turned into a download: neither is a failure.
        let code = error.code();
        let domain = error.domain().to_string();
        if (domain == "NSURLErrorDomain" && code == -999) || (domain == "WebKitErrorDomain" && code == 102) {
            return;
        }
        // Newer versions of macOS give only the address itself, older ones also its text.
        let of = |key| error.userInfo().objectForKey(key);
        let address = of(ns_string!("NSErrorFailingURLStringKey"))
            .and_then(|v| v.downcast::<NSString>().ok())
            .or_else(|| of(ns_string!("NSErrorFailingURLKey"))?.downcast::<NSURL>().ok()?.absoluteString())
            .map(|s| s.to_string());
        self.tell(Said::Failed { address: address.unwrap_or_default(), code, words: error.localizedDescription().to_string() });
    }

    pub(super) fn leave(&self, web: &WKWebView) {
        for off in [sel!(_setIconLoadingDelegate:), sel!(_setFindDelegate:)] {
            hook(web, off, None);
        }
        for key in WATCHED {
            unsafe { web.removeObserver_forKeyPath(self, &NSString::from_str(key)) };
        }
        unsafe {
            web.setNavigationDelegate(None);
            web.setUIDelegate(None);
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn hook(web: &WKWebView, setter: Sel, to: Option<&Listener>) {
    if web.respondsToSelector(setter) {
        let _: () = unsafe { objc2::runtime::MessageReceiver::send_message(web, setter, (to,)) };
    }
}

/// Sites should treat a page as the Safari whose engine draws it.
fn safari() -> String {
    let version = NSBundle::bundleWithPath(ns_string!("/Applications/Safari.app"))
        .and_then(|b| b.objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString")))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map_or_else(|| "18.0".into(), |s| s.to_string());
    format!("Version/{version} Safari/605.1.15")
}

/// Turns features of WebKit on or off. Gives how many of them there are.
fn switch(prefs: &WKPreferences, to: &[(&str, bool)]) -> usize {
    let class = WKPreferences::class();
    if class.metaclass().instance_method(sel!(_features)).is_none() || !prefs.respondsToSelector(sel!(_setEnabled:forFeature:)) {
        return 0;
    }
    let all: Retained<NSArray<NSObject>> = unsafe { msg_send![class, _features] };
    let mut found = 0;
    for feature in all {
        let key: Retained<NSString> = unsafe { msg_send![&*feature, key] };
        if let Some((_, on)) = to.iter().find(|m| key.to_string() == m.0) {
            let _: () = unsafe { msg_send![prefs, _setEnabled: *on, forFeature: &*feature] };
            found += 1;
        }
    }
    found
}

/// How every view of a site is set up.
pub(super) fn config(main: Main, site: &Site) -> Retained<WKWebViewConfiguration> {
    let config = unsafe { WKWebViewConfiguration::new(main) };
    unsafe {
        config.setWebsiteDataStore(&site.profile.0);
        config.setApplicationNameForUserAgent(Some(&NSString::from_str(&safari())));
        let prefs = config.preferences();
        switch(&prefs, &MODERN);
        prefs.setElementFullscreenEnabled(true);
        let _: () = msg_send![&*prefs, setValue: &*NSNumber::new_bool(true), forKey: ns_string!("developerExtrasEnabled")];
        let control = config.userContentController();
        super::hands::listen(main, &control);
        let closed = switch(&prefs, &[(CALLS, site.calls), (DIRECT, site.calls)]) == 2;
        if !closed && !site.calls {
            eprintln!("WebKit no longer lets this app switch off direct connections. A script takes them away from pages instead.");
        }
        for text in site.script.into_iter().chain((!closed && !site.calls).then_some(NO_CALLS)) {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                WKUserScript::alloc(main),
                &NSString::from_str(text),
                WKUserScriptInjectionTime::AtDocumentStart,
                false,
            );
            control.addUserScript(&script);
        }
        if let Some(teller) = site.teller {
            ears::attach(main, &control, teller);
        }
        if let Some(guard) = &site.guard {
            control.addContentRuleList(&guard.fence.0);
        }
        if let Some(fence) = &site.own {
            control.addContentRuleList(&fence.0);
        }
    }
    config
}

impl View {
    pub fn page(main: Main, site: &Site, said: Rc<dyn Fn(Said)>) -> Self {
        Self::with(main, &config(main, site)).listened(main, said, site)
    }

    pub(super) fn listened(self, main: Main, said: Hear, site: &Site) -> Self {
        self.wire(main, said, site.guard.as_ref().map(|g| g.mark.clone()), site.may.clone())
    }

    fn wired(main: Main, config: &WKWebViewConfiguration, said: Hear, mark: Option<(String, String)>, may: May) -> Self {
        Self::with(main, config).wire(main, said, mark, may)
    }

    fn wire(mut self, main: Main, said: Hear, mark: Option<(String, String)>, may: May) -> Self {
        let view = &mut self;
        let ivars = Ivars { said: RefCell::new(said), mark, may, typed: RefCell::default(), hop: RefCell::default(), icons: Cell::new(0) };
        let listener = Listener::new(main, ivars);
        unsafe {
            view.web.setInspectable(true);
            view.web.setAllowsBackForwardNavigationGestures(true);
            view.web.setAllowsMagnification(true);
            view.web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*listener)));
            view.web.setUIDelegate(Some(ProtocolObject::from_ref(&*listener)));
            for key in WATCHED {
                view.web.addObserver_forKeyPath_options_context(&listener, &NSString::from_str(key), NSKeyValueObservingOptions::New, std::ptr::null_mut());
            }
        }
        hook(&view.web, sel!(_setIconLoadingDelegate:), Some(&listener));
        hook(&view.web, sel!(_setFindDelegate:), Some(&listener));
        view.listener = Some(listener);
        self
    }

    /// May pages connect directly from now on? It counts for every page that is loaded after this. See `Site::calls`.
    pub fn calls(&self, on: bool) {
        let prefs = unsafe { self.web.configuration().preferences() };
        switch(&prefs, &[(CALLS, on), (DIRECT, on)]);
    }

    /// From now on `said` hears what this page tells. For a page that another one opened.
    pub fn hear(&self, said: Rc<dyn Fn(Said)>) {
        if let Some(listener) = &self.listener {
            listener.hear(said);
        }
    }

    /// Marks all places with this text and goes to the next one. The answer is `Said::Found`.
    pub fn find(&self, words: &str, back: bool) {
        if self.web.respondsToSelector(sel!(_findString:options:maxCount:)) {
            let how = FIND | if back { BACK } else { 0 };
            let _: () = unsafe { msg_send![&*self.web, _findString: &*NSString::from_str(words), options: how, maxCount: 1000usize] };
        }
    }

    pub fn find_done(&self) {
        if self.web.respondsToSelector(sel!(_hideFindUI)) {
            let _: () = unsafe { msg_send![&*self.web, _hideFindUI] };
        }
    }

    /// Lets the page itself draw a picture 32 points wide and high, and gives it as a PNG in base64. A picture of a few kilobytes can unpack to gigabytes: if that goes
    /// wrong, it goes wrong there and not in the app. The answer comes from the page, so it proves nothing.
    pub fn draw_small(&self, kind: &str, bytes: &[u8], done: impl Fn(Option<String>) + 'static) {
        let data = NSData::with_bytes(bytes).base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty());
        let (kind, names) = (NSString::from_str(kind), [ns_string!("data"), ns_string!("type")]);
        let values: [&AnyObject; 2] = [&data, &kind];
        let block = RcBlock::new(move |got: *mut AnyObject, _: *mut NSError| {
            done(unsafe { got.as_ref() }.and_then(|g| g.downcast_ref::<NSString>()).map(|s| s.to_string()));
        });
        unsafe {
            let world = WKContentWorld::worldWithName(ns_string!("small"), self.web.mtm());
            let with = NSDictionary::from_slices(&names, &values);
            self.web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(ns_string!(SMALL), Some(&with), None, &world, Some(&block));
        }
    }

    pub fn title(&self) -> String {
        unsafe { self.web.title() }.map(|s| s.to_string()).unwrap_or_default()
    }

    pub fn address(&self) -> String {
        unsafe { self.web.URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default()
    }

    pub fn loading(&self) -> bool {
        unsafe { self.web.isLoading() }
    }

    pub fn can_back(&self) -> bool {
        unsafe { self.web.canGoBack() }
    }

    pub fn can_forward(&self) -> bool {
        unsafe { self.web.canGoForward() }
    }

    pub fn back(&self) {
        let _ = unsafe { self.web.goBack() };
    }

    pub fn forward(&self) {
        let _ = unsafe { self.web.goForward() };
    }

    pub fn reload(&self, everything: bool) {
        let _ = unsafe { if everything { self.web.reloadFromOrigin() } else { self.web.reload() } };
    }

    pub fn stop(&self) {
        unsafe { self.web.stopLoading() };
    }
}
