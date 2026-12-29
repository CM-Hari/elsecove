//! A website, and what it tells the app about itself.
use super::{
    Main, Reply, View, dialog, files, hands, menu,
    run::{soon, text, yes},
    scene::Node,
    view::bare,
    web::{Live, OWN, WAY, Web},
};
use crate::common::{Guard, Item, MOST, May, NO_CALLS, Question, SECURE, SMALL, Said, Site, Teller, Trip, UNSAFE, here_host};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    hash::{BuildHasher, Hasher, RandomState},
    net::IpAddr,
    path::Path,
    rc::{Rc, Weak},
};
use webview2_com::{
    ContainsFullScreenElementChangedEventHandler, ContentLoadingEventHandler, ContextMenuRequestedEventHandler, DocumentTitleChangedEventHandler,
    DownloadStartingEventHandler, FaviconChangedEventHandler, FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler,
    GetFaviconCompletedHandler, HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler, PermissionRequestedEventHandler,
    ProcessFailedEventHandler, ScriptDialogOpeningEventHandler, ServerCertificateErrorDetectedEventHandler, SourceChangedEventHandler,
    WebResourceRequestedEventHandler, WebResourceResponseReceivedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{HSTRING, Interface, Result as Outcome};

/// Rules for what a page may call near home. The engine asks for each request there, so nothing has to be prepared. `direct`: http too, because no proxy looks at it.
/// The answer still comes a moment later, as on other systems: whoever asks is in the middle of something.
#[derive(Clone)]
pub struct Fence(Option<bool>);

impl Fence {
    /// For pages of a server. All they ask for goes through the proxy, which decides about it.
    pub fn build(main: Main, _: &Path, done: impl Fn(Result<Fence, String>) + 'static) {
        soon(main, move |_| done(Ok(Fence(None))));
    }

    /// The rules for your own spaces. `direct`: for pages that do not go through a proxy.
    pub fn own(main: Main, _: &Path, direct: bool, done: impl Fn(Result<Fence, String>) + 'static) {
        soon(main, move |_| done(Ok(Fence(Some(direct)))));
    }
}

/// What the engine asks us about. It knows only `*`, so this catches more than is meant, and `near` looks closer.
const ASKED: [&str; 12] = [
    "*://localhost*",
    "*://*.localhost*",
    "*://127.*",
    "*://0.0.0.0*",
    "*://168.63.129.16*",
    "*://192.0.0.192*",
    "*://169.254.*",
    "*://10.*",
    "*://192.168.*",
    "*://172.*",
    "*://100.*",
    "*://[*",
];

/// 2 for this computer and for where clouds hand out logins, 1 for the network around it, 0 for all others.
fn near(host: &str) -> u8 {
    if here_host(host) {
        return 2;
    }
    match host.trim_matches(['[', ']']).trim_end_matches('.').parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V4(ip)) => match ip.octets() {
            [168, 63, 129, 16] | [192, 0, 0, 192] | [169, 254, ..] => 2,
            [10, ..] | [192, 168, ..] | [172, 16..=31, ..] | [100, 64..=127, ..] => 1,
            _ => 0,
        },
        Ok(IpAddr::V6(ip)) if ip.segments()[0] & 0xfe00 == 0xfc00 || ip.segments()[0] & 0xffc0 == 0xfe80 => 1,
        _ => 0,
    }
}

pub(super) type Hear = Rc<dyn Fn(Said)>;

/// The world of the scripts beside a page in a phone.
pub(super) const BESIDE: &str = "beside";

/// Gives our scripts between a page and the app what they talk to it with on the other systems.
const BETWEEN: &str =
    "globalThis.webkit = { messageHandlers: { own: { postMessage: text => new Promise((yes, no) => __say(typeof text === 'string' ? text : '',
  (well, text) => well ? yes(text) : no(new Error(text)))) } } };";
/// The same for those beside it. Only the page itself counts, so frames get a way that leads nowhere.
const NEXT_TO: &str = "(() => { const say = globalThis.__say, whole = self === self.top;
  globalThis.webkit = { messageHandlers: { app: { postMessage: text => { if (whole && typeof text === 'string') say(text); } } } };
})();";

/// What a view is made of, so that a window that a page opens gets the same.
#[derive(Clone)]
pub(super) struct Recipe {
    scripts: Vec<(String, Option<&'static str>)>,
    fence: Option<bool>,
    /// Hears what the scripts beside a page in a phone tell.
    beside: Option<Rc<dyn Fn(String)>>,
    whole_screen: bool,
    /// May pages connect directly? A window that a page opens later follows the newest answer.
    calls: bool,
    /// What the page takes this computer for.
    agent: Option<(String, bool)>,
}

/// The console's script, and the one that hears it in our own world. An event with a name that no page knows leads from one to the other.
fn console() -> [(String, Option<&'static str>); 2] {
    thread_local!(static NAME: String = format!("{:x}", RandomState::new().build_hasher().finish()));
    let name = NAME.with(Clone::clone);
    [
        (format!("addEventListener('{name}', e => __say(['log', String(e.detail)]), true);"), Some(OWN)),
        (
            format!(
                "(() => {{ const send = dispatchEvent.bind(globalThis), Told = CustomEvent, window = {{ webkit: {{ messageHandlers: {{ log: {{ postMessage: detail => send(new Told('{name}', {{ detail }})) }} }} }} }};\n{}\n}})();",
                hands::CONSOLE
            ),
            None,
        ),
    ]
}

/// The scripts that tell the app about a page: one in the page's own world, and one between it and the app.
fn tells(t: Teller) -> [(String, Option<&'static str>); 2] {
    [(format!("{BETWEEN}\n{}", t.between), Some(OWN)), (t.inside.to_string(), None)]
}

impl Recipe {
    pub(super) fn of(site: &Site) -> Self {
        let mut scripts = console().to_vec();
        scripts.extend(site.script.map(|s| (s.to_string(), None)));
        scripts.extend(site.teller.into_iter().flat_map(tells));
        let fence = site.own.as_ref().and_then(|f| f.0);
        Self { scripts, fence, beside: None, whole_screen: true, calls: site.calls, agent: None }
    }

    pub(super) fn phone(mut self, heard: Rc<dyn Fn(String)>) -> Self {
        (self.beside, self.whole_screen) = (Some(heard), false);
        self
    }

    /// Hands them all to the engine, in place of the ones before.
    fn equip(&self, web: &Rc<Web>, live: &Live) {
        web.unscript(live);
        if !self.calls {
            web.script(live, NO_CALLS, None);
        }
        for (words, world) in &self.scripts {
            web.script(live, words, *world);
        }
        if let Some((agent, dark)) = &self.agent {
            web.cdp(live, "Emulation.setUserAgentOverride", json!({ "userAgent": agent }), |_| {});
            let scheme = if *dark { "dark" } else { "light" };
            web.cdp(live, "Emulation.setEmulatedMedia", json!({ "features": [{ "name": "prefers-color-scheme", "value": scheme }] }), |_| {});
            // The parts of the page that come from other sites run elsewhere and hear only this.
            let _ =
                unsafe { live.core.Settings() }.and_then(|s| s.cast::<ICoreWebView2Settings2>()).and_then(|s| unsafe { s.SetUserAgent(&HSTRING::from(agent)) });
        }
    }
}

/// Which place `find` shows, and how many there are.
#[derive(Default)]
struct Finding {
    words: String,
    at: usize,
    of: usize,
    by: Option<ICoreWebView2Find>,
}

pub(super) struct Listener {
    main: Main,
    web: RefCell<Weak<Web>>,
    said: RefCell<Hear>,
    mark: Option<(String, String)>,
    may: May,
    recipe: RefCell<Recipe>,
    /// The address the app itself is opening. It needs no permission.
    typed: RefCell<String>,
    /// The host of the last address that was let through and has not come yet. A redirect is asked for by that one.
    hop: RefCell<String>,
    /// The host of the page that is here.
    here: RefCell<String>,
    /// The number of the page that is on its way, and its address.
    coming: RefCell<Option<(u64, String)>>,
    /// This address became a file to save, and that is not a failure.
    file: RefCell<String>,
    /// The hosts of the frames in this page that are further away than the page is.
    far: Cell<bool>,
    title: RefCell<String>,
    address: RefCell<String>,
    finding: RefCell<Finding>,
}

/// The menu of the engine, held back until ours is closed.
struct Held {
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    wait: ICoreWebView2Deferral,
    inspect: Option<i32>,
    done: Cell<bool>,
}

impl Held {
    fn end(&self, with: Option<i32>) {
        if !self.done.replace(true) {
            unsafe {
                if let Some(id) = with {
                    let _ = self.args.SetSelectedCommandId(id);
                }
                let _ = self.args.SetHandled(true);
                let _ = self.wait.Complete();
            }
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.end(None);
    }
}

/// What the person clicked with the other mouse button.
pub struct Touched {
    pub link: String,
    pub field: bool,
    pub text: String,
    held: Rc<Held>,
}

impl Touched {
    /// Opens a menu there.
    pub fn show(self, main: Main, items: Vec<Item>) {
        menu::pop(main, items);
    }

    /// Shows the place in the developer tools.
    pub fn inspect(&self) -> Option<impl Fn(Main) + use<>> {
        let held = self.held.clone();
        held.inspect.map(|id| move |_: Main| held.end(Some(id)))
    }
}

/// A window that a page wants. If nobody makes one, the page hears that there is none.
struct Opening(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral);

impl Drop for Opening {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.SetHandled(true);
            let _ = self.1.Complete();
        }
    }
}

/// The host and the port that stand in an address.
fn place(address: &str) -> (String, Option<u16>) {
    let Some((scheme, rest)) = address.split_once("://") else { return Default::default() };
    // The first part of `data:text/html,http://…` is not the name of a way to get there.
    if scheme.eq_ignore_ascii_case("blob") || scheme.contains(':') {
        return Default::default();
    }
    let all = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let all = all.rsplit('@').next().unwrap_or("");
    let (host, port) = match all.rfind(']') {
        Some(i) => (&all[..=i], all[i + 1..].strip_prefix(':')),
        None => all.split_once(':').map_or((all, None), |(h, p)| (h, Some(p))),
    };
    (host.trim_matches(['[', ']']).to_ascii_lowercase(), port.and_then(|p| p.parse().ok()))
}

pub(super) fn host(address: &str) -> String {
    place(address.strip_prefix("blob:").unwrap_or(address)).0
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn field(fields: &ICoreWebView2HttpRequestHeaders, name: &str) -> String {
    let name = HSTRING::from(name);
    // Asking for one that is not there is an error, which would be written to the log.
    if yes(|b| unsafe { fields.Contains(&name, b) }) { text(|t| unsafe { fields.GetHeader(&name, t) }) } else { String::new() }
}

fn words(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT => "Could not connect to the server",
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "A server with this name could not be found",
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "The server could not be reached",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "The server took too long to answer",
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => "The server sent an answer that cannot be read",
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "The connection was lost",
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "This computer is not connected to the internet",
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "The server sent the page in circles",
        _ => "The page could not be opened",
    }
}

/// The server could not prove that it is the one it says.
fn unproven(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> bool {
    matches!(
        status,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
            | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
            | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS
    )
}

impl Listener {
    fn new(main: Main, said: Hear, mark: Option<(String, String)>, may: May, recipe: Recipe) -> Rc<Self> {
        Rc::new(Self {
            main,
            web: RefCell::default(),
            said: RefCell::new(said),
            mark,
            may,
            recipe: RefCell::new(recipe),
            typed: RefCell::default(),
            hop: RefCell::default(),
            here: RefCell::default(),
            coming: RefCell::default(),
            file: RefCell::default(),
            far: Cell::new(false),
            title: RefCell::default(),
            address: RefCell::default(),
            finding: RefCell::default(),
        })
    }

    fn get_ready(self: &Rc<Self>, web: &Rc<Web>, live: &Live) -> Outcome<()> {
        // Every event reaches for the listener again, so that a page that is gone tells nothing more.
        macro_rules! on {
            ($of:expr, $add:ident, $handler:ident, |$this:ident, $args:ident| $body:expr) => {{
                let (weak, mut token) = (Rc::downgrade(self), 0);
                let f = $handler::create(Box::new(move |_, $args| match weak.upgrade() {
                    Some($this) => $body,
                    None => Ok(()),
                }));
                unsafe { $of.$add(&f, &mut token)? };
            }};
        }
        let core = &live.core;
        bare(core, true)?;
        // Websites have no way to the app but the one of our own scripts.
        unsafe { core.Settings()?.SetIsWebMessageEnabled(false)? };
        on!(core, add_NavigationStarting, NavigationStartingEventHandler, |this, args| args.map_or(Ok(()), |a| this.decide(&a)));
        on!(core, add_FrameNavigationStarting, NavigationStartingEventHandler, |this, args| args.map_or(Ok(()), |a| this.decide_frame(&a)));
        on!(core, add_ContentLoading, ContentLoadingEventHandler, |this, args| args.map_or(Ok(()), |a| this.came(&a)));
        on!(core, add_NavigationCompleted, NavigationCompletedEventHandler, |this, args| args.map_or(Ok(()), |a| this.ended(&a)));
        on!(core, add_DocumentTitleChanged, DocumentTitleChangedEventHandler, |this, _args| this.look());
        on!(core, add_SourceChanged, SourceChangedEventHandler, |this, _args| this.look());
        on!(core, add_HistoryChanged, HistoryChangedEventHandler, |this, _args| this.look());
        on!(core, add_NewWindowRequested, NewWindowRequestedEventHandler, |this, args| args.map_or(Ok(()), |a| this.window(&a)));
        on!(core, add_ScriptDialogOpening, ScriptDialogOpeningEventHandler, |this, args| args.map_or(Ok(()), |a| this.question(&a)));
        on!(core, add_ProcessFailed, ProcessFailedEventHandler, |this, args| args.map_or(Ok(()), |a| this.crashed(&a)));
        on!(core, add_WindowCloseRequested, WindowCloseRequestedEventHandler, |this, _args| {
            this.tell(Said::Closed);
            Ok(())
        });
        // Pages get no camera, no microphone and nothing else that would need a question, as in the original.
        on!(core, add_PermissionRequested, PermissionRequestedEventHandler, |_this, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            unsafe {
                args.PermissionKind(&mut kind)?;
                // Every file is asked about when it comes.
                let ok = kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS;
                args.SetState(if ok { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
            }
        });
        // A page that fills the screen gets the whole window for it.
        on!(core, add_ContainsFullScreenElementChanged, ContainsFullScreenElementChangedEventHandler, |this, _args| {
            this.whole();
            Ok(())
        });
        on!(core.cast::<ICoreWebView2_4>()?, add_DownloadStarting, DownloadStartingEventHandler, |this, args| args.map_or(Ok(()), |a| this.carry(&a)));
        on!(core.cast::<ICoreWebView2_11>()?, add_ContextMenuRequested, ContextMenuRequestedEventHandler, |this, args| args.map_or(Ok(()), |a| this.menu(&a)));
        on!(core.cast::<ICoreWebView2_14>()?, add_ServerCertificateErrorDetected, ServerCertificateErrorDetectedEventHandler, |this, args| {
            let Some(args) = args else { return Ok(()) };
            // Apps on this computer make their own certificates, and nobody else can answer for this computer. On a server's pages "this computer" would be the wrong one.
            let ok = this.mark.is_none() && here_host(&host(&text(|t| unsafe { args.RequestUri(t) })));
            unsafe {
                args.SetAction(if ok { COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW } else { COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL })
            }
        });
        on!(core.cast::<ICoreWebView2_15>()?, add_FaviconChanged, FaviconChangedEventHandler, |this, _args| this.icon());
        on!(core.cast::<ICoreWebView2_18>()?, add_LaunchingExternalUriScheme, LaunchingExternalUriSchemeEventHandler, |_this, args| args
            .map_or(Ok(()), |a| unsafe { a.SetCancel(true) }));
        if self.mark.is_some() {
            on!(core.cast::<ICoreWebView2_2>()?, add_WebResourceResponseReceived, WebResourceResponseReceivedEventHandler, |this, args| args
                .map_or(Ok(()), |a| this.answered(&a)));
        }
        let fence = self.recipe.borrow().fence;
        if let Some(direct) = fence {
            let asks = core.cast::<ICoreWebView2_22>()?;
            for one in ASKED {
                let (all, from) = (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL);
                unsafe { asks.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from(one), all, from)? };
            }
            on!(core, add_WebResourceRequested, WebResourceRequestedEventHandler, |this, args| args.map_or(Ok(()), |a| this.asked(&a, direct)));
        }
        let me = Rc::downgrade(self);
        web.hear(OWN, move |web, id, said| {
            if let Some(this) = me.upgrade() {
                this.hears(web, id, &said);
            }
        });
        let recipe = self.recipe.borrow().clone();
        if let Some(heard) = recipe.beside.clone() {
            web.hear(BESIDE, move |web, _, said| {
                if let Some(words) = said.as_str().map(str::to_string) {
                    let heard = heard.clone();
                    soon(web.main, move |_| heard(words));
                }
            });
            // A finger leaves no scroll bars.
            web.cdp(live, "Emulation.setScrollbarsHidden", json!({ "hidden": true }), |_| {});
        }
        recipe.equip(web, live);
        Ok(())
    }

    fn page(&self) -> Option<(Rc<Web>, Rc<Live>)> {
        let web = self.web.borrow().upgrade()?;
        let live = web.live()?;
        Some((web, live))
    }

    /// Words of our own scripts, which wait in the page.
    fn hears(self: &Rc<Self>, web: &Rc<Web>, id: i64, said: &Value) {
        if let Some(text) = said.as_str() {
            let me = Rc::downgrade(web);
            let reply = Reply::new(move |well, text| {
                if let Some(web) = me.upgrade() {
                    web.answer(OWN, id, well, text);
                }
            });
            if !text.is_empty() && text.len() <= MOST {
                self.tell(Said::Told { text: text.into(), reply });
            }
        } else if !web.heard_key(said)
            && let (Some("log"), Some(words)) = (said[0].as_str(), said[1].as_str())
        {
            let (level, words) = words.split_once(' ').unwrap_or(("error", words));
            self.tell(Said::Log { bad: level != "warning", text: words.into() });
        }
    }

    pub(super) fn tell(self: &Rc<Self>, what: Said) {
        let this = self.clone();
        soon(self.main, move |_| {
            let said = this.said.borrow().clone();
            said(what);
        });
    }

    /// The app itself opens this address.
    pub(super) fn sends(&self, address: &str) {
        address.clone_into(&mut self.typed.borrow_mut());
    }

    /// Title, address or progress may be different now.
    fn look(self: &Rc<Self>) -> Outcome<()> {
        if let Some((_, live)) = self.page() {
            let (title, address) = (text(|t| unsafe { live.core.DocumentTitle(t) }), text(|t| unsafe { live.core.Source(t) }));
            // A page without a title gets its address for one.
            let bare = address.split_once("://").map_or("", |a| a.1).trim_end_matches('/');
            let named = !title.is_empty() && title != address && title.trim_end_matches('/') != bare;
            self.title.replace(if named { title } else { String::new() });
            self.address.replace(address);
        }
        self.tell(Said::Changed);
        Ok(())
    }

    fn decide(self: &Rc<Self>, args: &ICoreWebView2NavigationStartingEventArgs) -> Outcome<()> {
        let address = text(|t| unsafe { args.Uri(t) });
        if self.around(&address) {
            unsafe { args.SetCancel(true)? };
            self.refuse(&address, SECURE);
            return Ok(());
        }
        let (mut kind, mut id) = (COREWEBVIEW2_NAVIGATION_KIND::default(), 0);
        unsafe {
            args.NavigationId(&mut id)?;
            if let Ok(args) = args.cast::<ICoreWebView2NavigationStartingEventArgs3>() {
                args.NavigationKind(&mut kind)?;
            }
        }
        let (clicked, redirect) = unsafe { (yes(|b| args.IsUserInitiated(b)), yes(|b| args.IsRedirected(b))) };
        // The person's own way through the pages that have been here before.
        let again = matches!(kind, COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD | COREWEBVIEW2_NAVIGATION_KIND_RELOAD);
        // What is handed over has a kind of its own.
        let get = unsafe { args.RequestHeaders() }.map_or(true, |h| field(&h, "Content-Type").is_empty());
        let sent = !redirect && same(&self.typed.take(), &address);
        let by = if redirect { self.hop.borrow().clone() } else { self.here.borrow().clone() };
        let trip = Trip { address: &address, by: &by, window: false, clicked, sent, again: again && !redirect, next: redirect, frame: false, get };
        match (self.may)(&trip) {
            // The engine would only say that something went wrong.
            Ok(()) if place(&address).1.is_some_and(|p| UNSAFE.contains(&p)) => {
                unsafe { args.SetCancel(true)? };
                self.tell(Said::Failed { address, code: 103, words: "Not allowed to use restricted network port".into() });
            }
            Ok(()) => {
                self.hop.replace(host(&address));
                self.file.take();
                self.coming.replace(Some((id, address.clone())));
                self.tell(Said::Going { address });
            }
            Err(why) => {
                unsafe { args.SetCancel(true)? };
                // An address that sent on to this one is not on its way any more.
                self.coming.borrow_mut().take_if(|c| c.0 == id);
                self.tell(Said::Wants { address, by, fresh: false, why });
            }
        }
        Ok(())
    }

    /// A frame goes no closer to home than the page is and than whoever sends it there. It is refused in silence.
    fn decide_frame(self: &Rc<Self>, args: &ICoreWebView2NavigationStartingEventArgs) -> Outcome<()> {
        let address = text(|t| unsafe { args.Uri(t) });
        let top = self.here.borrow().clone();
        let from = unsafe { args.RequestHeaders() }.map(|h| host(&field(&h, "Referer"))).unwrap_or_default();
        let by = if !from.is_empty() && near(&from) < near(&top) { from } else { top.clone() };
        let trip = Trip { address: &address, by: &by, clicked: yes(|b| unsafe { args.IsUserInitiated(b) }), frame: true, get: true, ..Trip::default() };
        if self.around(&address) || (self.may)(&trip).is_err() {
            return unsafe { args.SetCancel(true) };
        }
        if !host(&address).is_empty() && near(&host(&address)) < near(&top) {
            self.far.set(true);
        }
        Ok(())
    }

    /// The engine wants something near home for this page.
    fn asked(&self, args: &ICoreWebView2WebResourceRequestedEventArgs, direct: bool) -> Outcome<()> {
        unsafe {
            let (request, mut kind) = (args.Request()?, COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default());
            args.ResourceContext(&mut kind)?;
            let address = text(|t| request.Uri(t));
            // Where pages and frames go is asked about elsewhere, and the proxy looks at http itself.
            if kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT || (!direct && address.starts_with("http:")) {
                return Ok(());
            }
            let (to, fields) = (near(&host(&address)), request.Headers()?);
            let mut from = field(&fields, "Origin");
            if host(&from).is_empty() {
                from = field(&fields, "Referer");
            }
            let from = host(&from);
            let ok = if !from.is_empty() {
                near(&from) >= to
            } else {
                // It hides who asks. Then every frame of the page has to be near enough.
                !self.far.get() && near(&self.here.borrow()) >= to
            };
            if to > 0
                && !ok
                && let Some((_, live)) = self.page()
            {
                args.SetResponse(&live.env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new())?)?;
            }
        }
        Ok(())
    }

    /// An answer has come. A page of the server's localhost has the proxy's mark.
    fn answered(self: &Rc<Self>, args: &ICoreWebView2WebResourceResponseReceivedEventArgs) -> Outcome<()> {
        let Some((name, value)) = &self.mark else { return Ok(()) };
        unsafe {
            let address = text(|t| args.Request().and_then(|r| r.Uri(t)));
            let main = self.coming.borrow().as_ref().is_some_and(|c| same(&c.1, &address));
            if !main || !here_host(&host(&address)) {
                return Ok(());
            }
            let (fields, name) = (args.Response()?.Headers()?, HSTRING::from(name));
            let marked = yes(|b| fields.Contains(&name, b)) && text(|t| fields.GetHeader(&name, t)) == *value;
            if !marked && let Some((_, live)) = self.page() {
                self.coming.take();
                let _ = live.core.Stop();
                let _ = live.core.Navigate(&HSTRING::from("about:blank"));
                self.refuse(&address, "This page did not come from the server, so it was not opened.");
            }
        }
        Ok(())
    }

    fn came(self: &Rc<Self>, args: &ICoreWebView2ContentLoadingEventArgs) -> Outcome<()> {
        if yes(|b| unsafe { args.IsErrorPage(b) }) {
            return Ok(());
        }
        if let Some((web, live)) = self.page() {
            web.came();
            self.here.replace(host(&text(|t| unsafe { live.core.Source(t) })));
        }
        self.far.set(false);
        self.look()?;
        self.tell(Said::Came);
        Ok(())
    }

    fn ended(self: &Rc<Self>, args: &ICoreWebView2NavigationCompletedEventArgs) -> Outcome<()> {
        let (mut id, mut status, mut code) = (0, COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0);
        unsafe {
            args.NavigationId(&mut id)?;
            args.WebErrorStatus(&mut status)?;
            if let Ok(more) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                more.HttpStatusCode(&mut code)?;
            }
        }
        let Some((_, address)) = self.coming.borrow_mut().take_if(|c| c.0 == id) else { return Ok(()) };
        // A server that says "not found" has answered, and its page is here.
        if yes(|b| unsafe { args.IsSuccess(b) }) || (code >= 400 && status == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN) {
            self.tell(Said::Finished);
        } else if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED || same(&self.file.take(), &address) {
            // Stopped on purpose, or turned into a download: neither is a failure.
            self.tell(Said::Changed);
        } else if unproven(status) {
            self.tell(Said::Failed { address, code: -1202, words: String::new() });
        } else {
            self.tell(Said::Failed { address, code: 1, words: words(status).into() });
        }
        Ok(())
    }

    /// The engine does not take this address at all.
    pub(super) fn unable(self: &Rc<Self>, address: &str, why: &str) {
        self.typed.take();
        self.tell(Said::Failed { address: address.into(), code: 1, words: why.into() });
    }

    fn crashed(self: &Rc<Self>, args: &ICoreWebView2ProcessFailedEventArgs) -> Outcome<()> {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        let all = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
        if all && let Some((web, _)) = self.page() {
            // The engine is gone with all its pages. It starts again when one of them is asked for.
            soon(self.main, move |_| web.world.lost());
        }
        if all || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            self.coming.take();
            self.tell(Said::Crashed);
        }
        Ok(())
    }

    fn window(self: &Rc<Self>, args: &ICoreWebView2NewWindowRequestedEventArgs) -> Outcome<()> {
        let address = text(|t| unsafe { args.Uri(t) });
        let clicked = yes(|b| unsafe { args.IsUserInitiated(b) });
        let by = self.here.borrow().clone();
        let trip = Trip { address: &address, by: &by, window: true, clicked, get: true, ..Trip::default() };
        match (self.may)(&trip) {
            Ok(()) => {
                let opening = Opening(args.clone(), unsafe { args.GetDeferral()? });
                self.another(address, opening);
            }
            Err(why) => {
                unsafe { args.SetHandled(true)? };
                self.tell(Said::Wants { address, by, fresh: true, why });
            }
        }
        Ok(())
    }

    /// The engine wants a page and opens the address in it itself. Whoever hears `Window` says who listens to it from then on.
    fn another(self: &Rc<Self>, address: String, opening: Opening) {
        let Some((web, _)) = self.page() else { return };
        let recipe = self.recipe.borrow().clone();
        let view = View::wired(self.main, web.world.clone(), Rc::new(|_| {}), self.mark.clone(), self.may.clone(), recipe);
        if let Some(listener) = &view.listener {
            listener.sends(&address);
        }
        view.web.when(move |_, live| {
            let _ = unsafe { opening.0.SetNewWindow(&live.core) };
        });
        self.tell(Said::Window(view));
    }

    fn carry(self: &Rc<Self>, args: &ICoreWebView2DownloadStartingEventArgs) -> Outcome<()> {
        let Some((web, _)) = self.page() else { return Ok(()) };
        self.file.replace(text(|t| unsafe { args.DownloadOperation()?.Uri(t) }));
        let this = self.clone();
        let heard = Rc::new(move |what| {
            let said = this.said.borrow().clone();
            said(Said::File(what));
        });
        files::carry(self.main, &web, args, heard)
    }

    fn question(self: &Rc<Self>, args: &ICoreWebView2ScriptDialogOpeningEventArgs) -> Outcome<()> {
        let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
        unsafe { args.Kind(&mut kind)? };
        // Leaving a page is never held up, as in the original.
        if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
            return unsafe { args.Accept() };
        }
        let from = host(&text(|t| unsafe { args.Uri(t) }));
        let who = if from.is_empty() { "This page says".into() } else { format!("{from} says") };
        let detail = text(|t| unsafe { args.Message(t) });
        let usual = (kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT).then(|| text(|t| unsafe { args.DefaultText(t) }));
        // Holding on to it keeps the page waiting until it is closed.
        let (args, wait, over) = (args.clone(), unsafe { args.GetDeferral()? }, self.page().and_then(|(w, _)| w.frame()).map(|f| f.win));
        soon(self.main, move |main| {
            let buttons: &[&str] = if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT { &["OK"] } else { &["OK", "Cancel"] };
            let q = Question { text: &who, detail: &detail, buttons, usual: 0, escape: buttons.len() - 1, warning: false };
            dialog::asked(main, over, &q, usual.as_deref(), move |n, typed| unsafe {
                if n == 0 {
                    let _ = args.SetResultText(&HSTRING::from(typed));
                    let _ = args.Accept();
                }
                let _ = wait.Complete();
            });
        });
        Ok(())
    }

    fn menu(self: &Rc<Self>, args: &ICoreWebView2ContextMenuRequestedEventArgs) -> Outcome<()> {
        unsafe {
            let (at, wait) = (args.ContextMenuTarget()?, args.GetDeferral()?);
            let (all, mut count) = (args.MenuItems()?, 0);
            all.Count(&mut count)?;
            let inspect = (0..count).filter_map(|i| all.GetValueAtIndex(i).ok()).find(|i| text(|t| i.Name(t)) == "inspectElement").and_then(|i| {
                let mut id = 0;
                i.CommandId(&mut id).ok().map(|()| id)
            });
            let some = |has: bool, f: &dyn Fn(*mut windows::core::PWSTR) -> Outcome<()>| if has { text(f) } else { String::new() };
            let touched = Touched {
                link: some(yes(|b| at.HasLinkUri(b)), &|t| at.LinkUri(t)),
                field: yes(|b| at.IsEditable(b)),
                text: some(yes(|b| at.HasSelection(b)), &|t| at.SelectionText(t)),
                held: Rc::new(Held { args: args.clone(), wait, inspect, done: Cell::new(false) }),
            };
            self.tell(Said::Menu(touched));
        }
        Ok(())
    }

    fn icon(self: &Rc<Self>) -> Outcome<()> {
        let Some((_, live)) = self.page() else { return Ok(()) };
        let me = Rc::downgrade(self);
        let done = GetFaviconCompletedHandler::create(Box::new(move |_, stream| {
            let bytes = stream.and_then(|s| super::paint::read(&s).ok()).unwrap_or_default();
            if let Some(this) = me.upgrade().filter(|_| !bytes.is_empty()) {
                this.tell(Said::Icon { nth: 0, bytes });
            }
            Ok(())
        }));
        unsafe { live.core.cast::<ICoreWebView2_15>()?.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done) }
    }

    fn whole(&self) {
        let Some((web, live)) = self.page() else { return };
        let full = yes(|b| unsafe { live.core.ContainsFullScreenElement(b) });
        if full && !self.recipe.borrow().whole_screen {
            return web.eval(Some(OWN), "String(document.exitFullscreen())".into(), false, |_| {});
        }
        let outer = web.node.parent();
        if let Some((all, outer)) = outer.as_ref().and_then(Node::parent).zip(outer) {
            all.only(full.then_some(&outer));
        }
    }

    /// The engine would open this address on this computer, though the page belongs to a server.
    fn around(&self, address: &str) -> bool {
        self.mark.is_some() && here_host(&host(address)) && address.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("https:"))
    }

    /// Refuses an address before anything connects. True when it did.
    pub(super) fn stops(self: &Rc<Self>, address: &str) -> bool {
        let stop = self.around(address);
        if stop {
            self.refuse(address, SECURE);
        }
        stop
    }

    fn refuse(self: &Rc<Self>, address: &str, why: &str) {
        self.tell(Said::Failed { address: address.into(), code: 0, words: why.into() });
    }

    fn found(self: &Rc<Self>) {
        let (at, of) = {
            let mut f = self.finding.borrow_mut();
            let Some(by) = f.by.clone() else { return };
            let (mut at, mut of) = (0, 0);
            let _ = unsafe { by.ActiveMatchIndex(&mut at).and_then(|()| by.MatchCount(&mut of)) };
            f.of = usize::try_from(of).unwrap_or(0);
            f.at = usize::try_from(at).unwrap_or(0).min(f.of);
            (f.at, f.of)
        };
        self.tell(Said::Found { at, of });
    }
}

impl View {
    /// May pages connect directly from now on? It counts for every page that is loaded after this. See `Site::calls`.
    pub fn calls(&self, on: bool) {
        let Some(listener) = self.listener.clone() else { return };
        if std::mem::replace(&mut listener.recipe.borrow_mut().calls, on) != on {
            self.again(listener);
        }
    }

    fn again(&self, listener: Rc<Listener>) {
        self.web.when(move |web, live| {
            let recipe = listener.recipe.borrow().clone();
            recipe.equip(web, live);
        });
    }

    pub fn page(main: Main, site: &Site, said: Rc<dyn Fn(Said)>) -> Self {
        Self::site(main, site, Recipe::of(site), said)
    }

    pub(super) fn site(main: Main, site: &Site, recipe: Recipe, said: Hear) -> Self {
        Self::wired(main, site.profile.0.clone(), said, site.guard.as_ref().map(|g: &Guard| g.mark.clone()), site.may.clone(), recipe)
    }

    fn wired(main: Main, world: Rc<super::profile::World>, said: Hear, mark: Option<(String, String)>, may: May, recipe: Recipe) -> Self {
        let listener = Listener::new(main, said, mark, may, recipe);
        let ears = listener.clone();
        let web = Web::new(main, world, (255, 255), move |web, live| {
            if let Err(e) = ears.get_ready(web, live) {
                eprintln!("a page is not ready: {e}");
            }
        });
        listener.web.replace(Rc::downgrade(&web));
        Self::around(web, Some(listener))
    }

    /// Gives the page other scripts from its next address on, and another device to believe in.
    pub(super) fn rescript(&self, agent: &str, dark: bool, open: &[&str], beside: &[&str], teller: Option<Teller>) {
        let Some(listener) = self.listener.clone() else { return };
        {
            let mut recipe = listener.recipe.borrow_mut();
            recipe.scripts = console().to_vec();
            recipe.scripts.extend(teller.into_iter().flat_map(tells));
            recipe.scripts.extend(open.iter().map(|s| (s.to_string(), None)));
            recipe.scripts.push((format!("{WAY}{NEXT_TO}"), Some(BESIDE)));
            recipe.scripts.extend(beside.iter().map(|s| (s.to_string(), Some(BESIDE))));
            recipe.agent = Some((agent.into(), dark));
        }
        self.again(listener);
    }

    /// From now on `said` hears what this page tells. For a page that another one opened.
    pub fn hear(&self, said: Rc<dyn Fn(Said)>) {
        if let Some(listener) = &self.listener {
            listener.said.replace(said);
        }
    }

    /// Saves what is at an address, the way the page itself would. It is told as `Said::File`.
    pub fn save(&self, address: &str) {
        let Some(listener) = self.listener.clone() else { return };
        // What the page made itself is only known in it.
        if address.starts_with("data:") || address.starts_with("blob:") {
            let click = format!("(() => {{ const a = document.createElement('a'); a.href = {}; a.download = ''; a.click(); return ''; }})()", json!(address));
            return self.web.eval(Some(OWN), click, false, |_| {});
        }
        // Everything else is opened out of sight, and its answer is made into a file.
        let (address, main) = (address.to_string(), self.web.main);
        let keep: Rc<RefCell<Option<Rc<Web>>>> = Rc::default();
        let mine = keep.clone();
        let web = Web::new(main, self.web.world.clone(), (255, 255), move |web, live| {
            web.told(live, "Fetch.requestPaused", |web, said| {
                let Some(live) = web.live() else { return };
                let (id, status) = (said["requestId"].clone(), said["responseStatusCode"].as_i64().unwrap_or(0));
                if (300..400).contains(&status) || status == 0 {
                    return web.cdp(&live, "Fetch.continueRequest", json!({ "requestId": id }), |_| {});
                }
                let named = |h: &Value, name: &str| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name));
                let mut fields = said["responseHeaders"].as_array().cloned().unwrap_or_default();
                let own = fields.iter().find(|h| named(h, "Content-Disposition")).and_then(|h| h["value"].as_str());
                let rest = own.and_then(|v| v.split_once(';')).map_or_else(String::new, |(_, r)| format!(";{r}"));
                fields.retain(|h| !named(h, "Content-Disposition"));
                fields.push(json!({ "name": "Content-Disposition", "value": format!("attachment{rest}") }));
                web.cdp(&live, "Fetch.continueResponse", json!({ "requestId": id, "responseCode": status, "responseHeaders": fields }), |_| {});
            });
            web.cdp(live, "Fetch.enable", json!({ "patterns": [{ "urlPattern": "*", "resourceType": "Document", "requestStage": "Response" }] }), |_| {});
            let (me, listener, mut token) = (Rc::downgrade(web), listener.clone(), 0);
            let starts = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let (Some(web), Some(args)) = (me.upgrade(), args) else { return Ok(()) };
                let said = listener.said.borrow().clone();
                files::carry(web.main, &web, &args, Rc::new(move |what| said(Said::File(what))))
            }));
            let done = mine.clone();
            let ends = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                // From here on only the file keeps it.
                if let Some(web) = done.take() {
                    super::run::wait(web.main, std::time::Duration::from_secs(1), move |_| web.close());
                }
                Ok(())
            }));
            unsafe {
                let _ = live.core.cast::<ICoreWebView2_4>().and_then(|c| c.add_DownloadStarting(&starts, &mut token));
                let _ = live.core.add_NavigationCompleted(&ends, &mut token);
            }
        });
        web.when(move |_, live| {
            let _ = unsafe { live.core.Navigate(&HSTRING::from(address)) };
        });
        keep.replace(Some(web));
    }

    /// Marks all places with this text and goes to the next one. The answer is `Said::Found`.
    pub fn find(&self, words: &str, back: bool) {
        let Some(listener) = self.listener.clone() else { return };
        let words = words.to_string();
        self.web.when(move |_, live| {
            let known = listener.finding.borrow().by.clone().filter(|_| listener.finding.borrow().words == words && listener.finding.borrow().of > 0);
            if let Some(find) = known {
                let _ = unsafe { if back { find.FindPrevious() } else { find.FindNext() } };
                return listener.found();
            }
            let start = || unsafe {
                let find = live.core.cast::<ICoreWebView2_28>()?.Find()?;
                let how = live.env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
                how.SetFindTerm(&HSTRING::from(&words))?;
                how.SetShouldHighlightAllMatches(true)?;
                how.SetSuppressDefaultFindDialog(true)?;
                if listener.finding.borrow().by.is_none() {
                    let (a, b, mut token) = (Rc::downgrade(&listener), Rc::downgrade(&listener), 0);
                    let count = move |_, _| {
                        if let Some(l) = a.upgrade() {
                            l.found();
                        }
                        Ok(())
                    };
                    let index = move |_, _| {
                        if let Some(l) = b.upgrade() {
                            l.found();
                        }
                        Ok(())
                    };
                    find.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(count)), &mut token)?;
                    find.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(index)), &mut token)?;
                }
                listener.finding.replace(Finding { words: words.clone(), at: 0, of: 0, by: Some(find.clone()) });
                let me = Rc::downgrade(&listener);
                let started = webview2_com::FindStartCompletedHandler::create(Box::new(move |_| {
                    if let Some(l) = me.upgrade() {
                        l.found();
                    }
                    Ok(())
                }));
                find.Start(&how, &started)
            };
            let begun: Outcome<()> = start();
            if begun.is_err() {
                listener.tell(Said::Found { at: 0, of: 0 });
            }
        });
    }

    pub fn find_done(&self) {
        if let Some(listener) = &self.listener {
            let mut f = listener.finding.borrow_mut();
            (f.words, f.at, f.of) = (String::new(), 0, 0);
            if let Some(by) = &f.by {
                let _ = unsafe { by.Stop() };
            }
        }
    }

    /// Lets the page itself draw a picture 32 points wide and high, and gives it as a PNG in base64. A picture of a few kilobytes can unpack to gigabytes: if that goes
    /// wrong, it goes wrong there and not in the app. The answer comes from the page, so it proves nothing.
    pub fn draw_small(&self, kind: &str, bytes: &[u8], done: impl Fn(Option<String>) + 'static) {
        let words = format!("(async () => {{ const data = {}, type = {};\n{SMALL}\n}})()", json!(BASE64_STANDARD.encode(bytes)), json!(kind));
        self.web.eval(Some("small"), words, true, move |got| done(got.ok()));
    }

    pub fn title(&self) -> String {
        self.listener.as_ref().map(|l| l.title.borrow().clone()).unwrap_or_default()
    }

    pub fn address(&self) -> String {
        self.listener.as_ref().map(|l| l.address.borrow().clone()).unwrap_or_default()
    }

    pub fn loading(&self) -> bool {
        self.listener.as_ref().is_some_and(|l| l.coming.borrow().is_some())
    }

    pub fn can_back(&self) -> bool {
        self.is(|core, b| unsafe { core.CanGoBack(b) })
    }

    pub fn can_forward(&self) -> bool {
        self.is(|core, b| unsafe { core.CanGoForward(b) })
    }

    pub fn back(&self) {
        self.web.when(|_, live| _ = unsafe { live.core.GoBack() });
    }

    pub fn forward(&self) {
        self.web.when(|_, live| _ = unsafe { live.core.GoForward() });
    }

    pub fn reload(&self, everything: bool) {
        self.web.when(move |web, live| web.cdp(live, "Page.reload", json!({ "ignoreCache": everything }), |_| {}));
    }

    pub fn stop(&self) {
        if let Some(live) = self.web.live() {
            let _ = unsafe { live.core.Stop() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_host() {
        for (address, want, port) in [
            ("http://localhost:3000/a", "localhost", Some(3000)),
            ("https://User:pw@Shop.Example/?x=a@b", "shop.example", None),
            ("http://[::1]:80/", "::1", Some(80)),
            ("about:blank", "", None),
            ("data:text/html,http://localhost/", "", None),
        ] {
            assert_eq!(place(address), (want.into(), port), "{address}");
        }
        assert_eq!(host("blob:http://localhost:3000/1-2"), "localhost");
    }

    #[test]
    fn knows_what_is_near() {
        for h in ["localhost", "a.localhost", "127.9.9.9", "::1", "::ffff:127.0.0.1", "0.0.0.0", "169.254.169.254", "168.63.129.16"] {
            assert_eq!(near(h), 2, "{h}");
        }
        for h in ["10.0.0.1", "192.168.1.1", "172.16.0.1", "172.31.255.1", "100.64.0.1", "fd00::1", "fe80::1", "::ffff:10.0.0.1"] {
            assert_eq!(near(h), 1, "{h}");
        }
        for h in ["example.com", "172.32.0.1", "100.128.0.1", "10.example.com", "8.8.8.8", "2606:4700::1111", ""] {
            assert_eq!(near(h), 0, "{h}");
        }
    }
}
