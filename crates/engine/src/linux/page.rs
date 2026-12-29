//! A website, and what it tells the app about itself.
use super::{
    Main, Reply, View, dialog, files, hands, menu,
    run::soon,
    stage::Stage,
    view::{script, words},
};
use crate::{
    common::{Guard, Item, MOST, May, NO_CALLS, No, Question, SECURE, SMALL, Said, Site, Teller, Trip, UNSAFE, here_host},
    rules,
};
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::{Rc, Weak},
};
use webkit6::{
    ContextMenu, ContextMenuAction, Download, FindOptions, HitTestResult, LoadEvent, NavigationAction, NavigationPolicyDecision, NavigationType, NetworkError,
    NetworkSession, PolicyDecision, PolicyDecisionType, PolicyError, ResponsePolicyDecision, ScriptDialog, ScriptDialogType, Settings, UserContentFilter,
    UserContentFilterStore, UserContentInjectedFrames, UserContentManager, UserStyleLevel, UserStyleSheet, WebProcessTerminationReason, WebView, prelude::*,
};

/// Rules that WebKit itself keeps for a page.
#[derive(Clone)]
pub struct Fence(UserContentFilter);

impl Fence {
    /// Prepares the rules for pages of a server. WebKit keeps them in this folder.
    pub fn build(_: Main, folder: &Path, done: impl Fn(Result<Fence, String>) + 'static) {
        Self::compile(folder, "fence", &[rules::fence(), rules::frames()].concat(), done);
    }

    /// The rules for your own spaces. `direct`: for pages that do not go through a proxy.
    pub fn own(_: Main, folder: &Path, direct: bool, done: impl Fn(Result<Fence, String>) + 'static) {
        let name = if direct { "direct" } else { "own" };
        let (done, place) = (Rc::new(done), folder.to_path_buf());
        Self::compile(folder, name, &[rules::own(direct, true), rules::frames()].concat(), move |fence| match fence {
            Ok(fence) => done(Ok(fence)),
            // An older WebKit knows only the whole page.
            Err(_) => {
                let done = done.clone();
                Self::compile(&place, name, &rules::own(direct, false), move |fence| done(fence));
            }
        });
    }

    fn compile(folder: &Path, name: &str, rules: &[String], done: impl Fn(Result<Fence, String>) + 'static) {
        let store = UserContentFilterStore::new(&folder.to_string_lossy());
        let text = glib::Bytes::from_owned(format!("[{}]", rules.join(",")).into_bytes());
        let keep = store.clone();
        store.save(name, &text, None::<&gio::Cancellable>, move |got| {
            let _ = &keep;
            done(got.map(Fence).map_err(|e| e.message().into()));
        });
    }
}

pub(super) type Hear = Rc<dyn Fn(Said)>;

/// What a view is made of, so that a window that a page opens gets the same.
#[derive(Clone)]
pub(super) struct Recipe {
    scripts: Vec<(String, Option<&'static str>, bool)>,
    filters: Vec<UserContentFilter>,
    /// Hears what the scripts beside a page in a phone tell.
    beside: Option<Rc<dyn Fn(String)>>,
    whole_screen: bool,
    /// May pages connect directly? A window that a page opens later follows the newest answer.
    calls: Rc<Cell<bool>>,
}

/// What connects around the proxy: calls, and WebTransport, which also reaches this computer's own localhost. False if this WebKit has no switch for the second one.
fn switch(settings: &Settings, on: bool) -> bool {
    settings.set_enable_webrtc(on);
    let Some(all) = Settings::all_features() else { return false };
    let found = (0..all.length()).filter_map(|i| all.get(i)).find(|f| f.identifier().is_some_and(|name| name.starts_with("WebTransport")));
    if let Some(feature) = &found {
        // Where calls are allowed, WebKit's own choice stays.
        settings.set_feature_enabled(feature, on && feature.is_default_value());
    }
    found.is_some()
}

/// The world of the scripts beside a page in a phone.
pub(super) const BESIDE: &str = "beside";

/// Nobody says here which frame a message comes from. Only the page itself counts, so frames get a way that leads nowhere.
const DEAF: &str = "if (window !== window.top) Object.defineProperty(window, 'webkit', { value: { messageHandlers: { app: { postMessage() {} } } } });";

impl Recipe {
    pub(super) fn of(site: &Site) -> Self {
        let mut scripts = vec![(hands::CONSOLE.to_string(), None, true)];
        if !site.calls && !switch(&Settings::new(), false) {
            scripts.push((NO_CALLS.to_string(), None, true));
        }
        scripts.extend(site.script.map(|s| (s.to_string(), None, true)));
        if let Some(t) = site.teller {
            scripts.extend(tells(t));
        }
        let filters = site.guard.iter().map(|g| &g.fence).chain(&site.own).map(|f| f.0.clone()).collect();
        Self { scripts, filters, beside: None, whole_screen: true, calls: Rc::new(Cell::new(site.calls)) }
    }

    pub(super) fn phone(mut self, heard: Rc<dyn Fn(String)>) -> Self {
        (self.beside, self.whole_screen) = (Some(heard), false);
        self
    }

    fn control(&self) -> UserContentManager {
        let control = UserContentManager::new();
        control.register_script_message_handler("log", None);
        control.register_script_message_handler_with_reply("own", Some("own"));
        for (text, world, everywhere) in &self.scripts {
            script(&control, text, *world, *everywhere);
        }
        for filter in &self.filters {
            control.add_filter(filter);
        }
        if let Some(heard) = self.beside.clone() {
            control.register_script_message_handler("app", Some(BESIDE));
            control.connect_script_message_received(Some("app"), move |_, words| {
                if let Some(main) = Main::new().filter(|_| words.is_string()) {
                    let (heard, text) = (heard.clone(), words.to_str().to_string());
                    soon(main, move |_| heard(text));
                }
            });
            // A finger leaves no scroll bars. The page cannot see this rule or take it back.
            let rule = "::-webkit-scrollbar { display: none !important; }";
            control.add_style_sheet(&UserStyleSheet::new(rule, UserContentInjectedFrames::AllFrames, UserStyleLevel::User, &[], &[]));
        }
        control
    }

    fn settings(&self) -> Settings {
        let settings = Settings::new();
        settings.set_enable_developer_extras(true);
        settings.set_enable_fullscreen(self.whole_screen);
        settings.set_enable_media_stream(true);
        switch(&settings, self.calls.get());
        settings.set_enable_smooth_scrolling(true);
        settings.set_javascript_can_open_windows_automatically(true);
        settings
    }
}

/// The scripts that tell the app about a page: one in the page's own world, and one between it and the app.
pub(super) fn tells(t: Teller) -> [(String, Option<&'static str>, bool); 2] {
    [(t.between.to_string(), Some("own"), true), (t.inside.to_string(), None, true)]
}

/// Which place `find` shows, and how many there are.
#[derive(Default)]
struct Finding {
    words: String,
    at: usize,
    of: usize,
}

pub(super) struct Listener {
    main: Main,
    web: glib::WeakRef<WebView>,
    said: RefCell<Hear>,
    mark: Option<(String, String)>,
    may: May,
    recipe: Recipe,
    /// The address the app itself is opening. It needs no permission.
    typed: RefCell<String>,
    /// The host of the last address that was let through and has not come yet. A redirect is asked for by that one.
    hop: RefCell<String>,
    /// The host of the page that is here.
    here: RefCell<String>,
    /// Another page is on its way and has not come yet.
    coming: Cell<bool>,
    finding: RefCell<Finding>,
}

thread_local! { static LISTENERS: RefCell<Vec<Weak<Listener>>> = const { RefCell::new(Vec::new()) }; }

/// A download has started. The page it belongs to tells of it.
pub(super) fn saves(download: &Download) {
    let web = download.web_view();
    let who = LISTENERS.with_borrow(|all| all.iter().filter_map(Weak::upgrade).find(|l| web.is_some() && l.web.upgrade() == web));
    match who {
        Some(listener) => listener.carry(download),
        None => download.cancel(),
    }
}

/// What the person clicked with the other mouse button.
pub struct Touched {
    pub link: String,
    pub field: bool,
    pub text: String,
    inspect: Option<gio::Action>,
}

impl Touched {
    /// Opens a menu there.
    pub fn show(self, main: Main, items: Vec<Item>) {
        menu::pop(main, items);
    }

    /// Shows the place in the developer tools. Works while no other menu has been opened on the page.
    pub fn inspect(&self) -> Option<impl Fn(Main) + use<>> {
        let action = self.inspect.clone()?;
        Some(move |_: Main| action.activate(None))
    }
}

fn host(address: &str) -> String {
    glib::Uri::parse(address, glib::UriFlags::NONE).ok().and_then(|u| u.host()).map(|h| h.trim_matches(['[', ']']).to_ascii_lowercase()).unwrap_or_default()
}

fn text(s: Option<glib::GString>) -> String {
    s.map(|s| s.to_string()).unwrap_or_default()
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_end_matches('/') == b.trim_end_matches('/')
}

impl Listener {
    fn new(main: Main, web: &WebView, control: &UserContentManager, said: Hear, mark: Option<(String, String)>, may: May, recipe: Recipe) -> Rc<Self> {
        let this = Rc::new(Self {
            main,
            web: web.downgrade(),
            said: RefCell::new(said),
            mark,
            may,
            recipe,
            typed: RefCell::default(),
            hop: RefCell::default(),
            here: RefCell::default(),
            coming: Cell::new(false),
            finding: RefCell::default(),
        });
        LISTENERS.with_borrow_mut(|all| {
            all.retain(|l| l.strong_count() > 0);
            all.push(Rc::downgrade(&this));
        });
        this.wire(web, control);
        this
    }

    fn wire(self: &Rc<Self>, web: &WebView, control: &UserContentManager) {
        // Every signal reaches for the listener again, so that a page that is gone tells nothing more.
        macro_rules! with {
            ($else:expr, |$this:ident $(, $arg:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                move |$($arg),*| match weak.upgrade() {
                    Some($this) => $body,
                    None => $else,
                }
            }};
        }
        web.connect_title_notify(with!((), |this, _w| this.tell(Said::Changed)));
        web.connect_uri_notify(with!((), |this, _w| this.tell(Said::Changed)));
        web.connect_is_loading_notify(with!((), |this, _w| this.tell(Said::Changed)));
        if let Some(list) = web.back_forward_list() {
            list.connect_local(
                "changed",
                false,
                with!(None, |this, _all| {
                    this.tell(Said::Changed);
                    None
                }),
            );
        }
        web.connect_decide_policy(with!(false, |this, _w, decision, kind| this.decide(decision, kind)));
        web.connect_load_changed(with!((), |this, w, event| this.moved(w, event)));
        web.connect_load_failed(with!(true, |this, _w, _event, address, error| this.failed(address, error)));
        web.connect_load_failed_with_tls_errors(with!(false, |this, w, address, paper, _wrong| this.unproven(w, address, paper)));
        web.connect_web_process_terminated(with!((), |this, _w, why| {
            if why != WebProcessTerminationReason::TerminatedByApi {
                this.tell(Said::Crashed);
            }
        }));
        web.connect_create(with!(None, |this, w, action| this.window(w, action)));
        web.connect_close(with!((), |this, _w| this.tell(Said::Closed)));
        web.connect_script_dialog(with!(false, |this, w, dialog| this.question(w, dialog)));
        web.connect_run_file_chooser(|w, asked| {
            let asked = asked.clone();
            let (many, filter, over) = (asked.selects_multiple(), asked.mime_types_filter(), w.root().and_downcast::<gtk::Window>());
            dialog::files(over, many, filter, move |all| {
                let all: Vec<String> = all.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                if all.is_empty() { asked.cancel() } else { asked.select_files(&all.iter().map(String::as_str).collect::<Vec<_>>()) }
            });
            true
        });
        // Pages get no camera, no microphone and nothing else that would need a question, as in the original.
        web.connect_permission_request(|_, asked| {
            asked.deny();
            true
        });
        web.connect_context_menu(with!(true, |this, w, usual, hit| this.menu(w, usual, hit)));
        web.connect_favicon_notify(with!((), |this, w| {
            if let Some(icon) = w.favicon() {
                this.tell(Said::Icon { nth: 0, bytes: icon.save_to_png_bytes().to_vec() });
            }
        }));
        if let Some(find) = web.find_controller() {
            find.connect_found_text(with!((), |this, _f, n| {
                let (at, of) = {
                    let mut f = this.finding.borrow_mut();
                    f.of = n as usize;
                    // Backwards from the start means the last one.
                    f.at = if f.at == 0 { f.of } else { f.at.min(f.of) };
                    (f.at, f.of)
                };
                this.tell(Said::Found { at, of });
            }));
            find.connect_failed_to_find_text(with!((), |this, _f| this.tell(Said::Found { at: 0, of: 0 })));
        }
        // A page that fills the screen gets the whole window for it.
        let whole = |w: &WebView, yes: bool| {
            let outer = w.parent();
            if let Some((stage, outer)) = outer.as_ref().and_then(|o| o.parent()).and_downcast::<Stage>().zip(outer) {
                stage.only(yes.then_some(&outer));
            }
            false
        };
        web.connect_enter_fullscreen(move |w| whole(w, true));
        web.connect_leave_fullscreen(move |w| whole(w, false));

        control.connect_script_message_received(
            Some("log"),
            with!((), |this, _c, words| {
                let text = words.to_str();
                let (level, words) = text.split_once(' ').unwrap_or(("error", &text));
                this.tell(Said::Log { bad: level != "warning", text: words.into() });
            }),
        );
        control.connect_script_message_with_reply_received(
            Some("own"),
            with!(false, |this, _c, words, reply| {
                let reply = Reply::new(reply, words);
                let text = if words.is_string() { words.to_str().to_string() } else { String::new() };
                if !text.is_empty() && text.len() <= MOST {
                    this.tell(Said::Told { text, reply });
                }
                true
            }),
        );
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

    fn decide(self: &Rc<Self>, decision: &PolicyDecision, kind: PolicyDecisionType) -> bool {
        if kind == PolicyDecisionType::Response {
            return decision.downcast_ref::<ResponsePolicyDecision>().is_some_and(|d| self.answered(d));
        }
        // A new window is asked about where it is made.
        if kind == PolicyDecisionType::NewWindowAction {
            decision.use_();
            return true;
        }
        let Some(action) = decision.downcast_ref::<NavigationPolicyDecision>().and_then(|d| d.navigation_action()) else { return false };
        let address = text(action.request().and_then(|r| r.uri()));
        if self.around(&address) {
            decision.ignore();
            let this = self.clone();
            self.unless_frame(&action, address.clone(), move || this.refuse(&address, SECURE));
            return true;
        }
        match self.judge(&action, &address, false) {
            // WebKit would stay silent and show nothing.
            Ok(()) if glib::Uri::parse(&address, glib::UriFlags::NONE).is_ok_and(|u| u16::try_from(u.port()).is_ok_and(|p| UNSAFE.contains(&p))) => {
                decision.ignore();
                let this = self.clone();
                let words = "Not allowed to use restricted network port";
                self.unless_frame(&action, address.clone(), move || this.tell(Said::Failed { address: address.clone(), code: 103, words: words.into() }));
            }
            Ok(()) => decision.use_(),
            Err((why, by)) => {
                decision.ignore();
                let this = self.clone();
                self.unless_frame(&action, address.clone(), move || this.tell(Said::Wants { address: address.clone(), by: by.clone(), fresh: false, why }));
            }
        }
        true
    }

    /// WebKit does not say here whether a page wants to go there, or only a frame in it. A frame is refused in silence, so the page is asked which frames it has.
    fn unless_frame(&self, action: &NavigationAction, address: String, then: impl Fn() + 'static) {
        let Some(web) = self.web.upgrade() else { return };
        // After a click it was the person's own wish. A page that is not on its way anywhere cannot be sent on.
        if action.is_user_gesture() {
            return then();
        }
        if action.is_redirect() && !self.coming.get() {
            return;
        }
        let with = glib::VariantDict::new(None);
        with.insert("to", address);
        let look = "return String([...document.querySelectorAll('iframe, frame')].some(f => f.src === to))";
        web.call_async_javascript_function(look, Some(&with.end()), Some("own"), None, None::<&gio::Cancellable>, move |got| {
            if words(got).as_deref() != Ok("true") {
                then();
            }
        });
    }

    fn answered(self: &Rc<Self>, d: &ResponsePolicyDecision) -> bool {
        let Some(response) = d.response() else { return false };
        let (address, fields) = (text(response.uri()), response.http_headers());
        let field = |name: &str| fields.as_ref().and_then(|h| h.one(name)).map(|v| v.to_string());
        let marked = self.mark.as_ref().is_none_or(|(header, value)| !here_host(&host(&address)) || field(header).as_ref() == Some(value));
        // A file that the site itself wants to have saved comes with this word.
        let saved = field("Content-Disposition").is_some_and(|v| v.trim_start().to_ascii_lowercase().starts_with("attachment"));
        if !marked {
            d.ignore();
            if d.is_main_frame_main_resource() {
                self.refuse(&address, "This page did not come from the server, so it was not opened.");
            }
        } else if saved || !d.is_mime_type_supported() {
            d.download();
        } else {
            d.use_();
        }
        true
    }

    fn moved(self: &Rc<Self>, web: &WebView, event: LoadEvent) {
        match event {
            LoadEvent::Started | LoadEvent::Redirected => {
                self.coming.set(true);
                self.tell(Said::Going { address: text(web.uri()) });
            }
            LoadEvent::Committed => {
                self.coming.set(false);
                self.here.replace(host(&text(web.uri())));
                self.tell(Said::Came);
            }
            LoadEvent::Finished => {
                // It is told after a failure too.
                if !self.coming.replace(false) {
                    self.tell(Said::Finished);
                }
            }
            _ => {}
        }
    }

    fn failed(self: &Rc<Self>, address: &str, error: &glib::Error) -> bool {
        // Stopped on purpose, or turned into a download: neither is a failure.
        if !error.matches(NetworkError::Cancelled) && !error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) {
            self.tell(Said::Failed { address: address.into(), code: 1, words: error.message().into() });
        }
        true
    }

    /// Apps on this computer make their own certificates, and nobody else can answer for this computer. On a server's pages "this computer" would be the wrong one.
    fn unproven(self: &Rc<Self>, web: &WebView, address: &str, paper: &gio::TlsCertificate) -> bool {
        let name = host(address);
        match web.network_session().filter(|_| self.mark.is_none() && here_host(&name)) {
            Some(session) => {
                session.allow_tls_certificate_for_host(paper, &name);
                self.sends(address);
                web.load_uri(address);
            }
            None => self.tell(Said::Failed { address: address.into(), code: -1202, words: String::new() }),
        }
        true
    }

    fn window(self: &Rc<Self>, web: &WebView, action: &NavigationAction) -> Option<gtk::Widget> {
        let address = text(action.request().and_then(|r| r.uri()));
        match self.judge(action, &address, true) {
            Ok(()) => Some(self.another(web, address)),
            Err((why, by)) => {
                self.tell(Said::Wants { address, by, fresh: true, why });
                None
            }
        }
    }

    /// WebKit wants the page now and tells it to open the address itself. Whoever hears `Window` says who listens to it from then on.
    fn another(self: &Rc<Self>, web: &WebView, address: String) -> gtk::Widget {
        let control = self.recipe.control();
        let made = WebView::builder().related_view(web).user_content_manager(&control).settings(&self.recipe.settings()).build();
        let view = View::wired(self.main, made.clone(), &control, Rc::new(|_| {}), self.mark.clone(), self.may.clone(), self.recipe.clone());
        if let Some(listener) = &view.listener {
            listener.sends(&address);
        }
        self.tell(Said::Window(view));
        made.upcast()
    }

    fn judge(&self, action: &NavigationAction, address: &str, window: bool) -> Result<(), (No, String)> {
        let redirect = action.is_redirect();
        let sent = !window && !redirect && same(&self.typed.take(), address);
        // The person's own way through the pages that have been here before.
        let again = matches!(action.navigation_type(), NavigationType::BackForward | NavigationType::Reload | NavigationType::FormResubmitted);
        let by = if redirect { self.hop.borrow().clone() } else { self.here.borrow().clone() };
        let get = action.request().and_then(|r| r.http_method()).is_none_or(|m| m == "GET");
        let trip = Trip { address, by: &by, window, clicked: action.is_user_gesture(), sent, again: again && !redirect, next: redirect, frame: false, get };
        let answer = (self.may)(&trip);
        if answer.is_ok() && !window {
            self.hop.replace(host(address));
        }
        answer.map_err(|no| (no, by))
    }

    fn carry(self: &Rc<Self>, download: &Download) {
        let this = self.clone();
        files::carry(
            self.main,
            download,
            Rc::new(move |what| {
                let said = this.said.borrow().clone();
                said(Said::File(what));
            }),
        );
    }

    fn question(&self, web: &WebView, dialog: &ScriptDialog) -> bool {
        let kind = dialog.dialog_type();
        // Leaving a page is never held up, as in the original.
        if kind == ScriptDialogType::BeforeUnloadConfirm {
            dialog.confirm_set_confirmed(true);
            return true;
        }
        let from = self.here.borrow().clone();
        let who = if from.is_empty() { "This page says".into() } else { format!("{from} says") };
        let buttons: &[&str] = if kind == ScriptDialogType::Alert { &["OK"] } else { &["OK", "Cancel"] };
        let (detail, usual) = (text(dialog.message()), (kind == ScriptDialogType::Prompt).then(|| text(dialog.prompt_get_default_text())));
        let q = Question { text: &who, detail: &detail, buttons, usual: 0, escape: buttons.len() - 1, warning: false };
        // Holding on to it keeps the page waiting until it is closed.
        let dialog = dialog.clone();
        dialog::asked(self.main, web.root().and_downcast::<gtk::Window>(), &q, usual.as_deref(), move |n, typed| {
            match kind {
                ScriptDialogType::Confirm => dialog.confirm_set_confirmed(n == 0),
                ScriptDialogType::Prompt if n == 0 => dialog.prompt_set_text(&typed),
                _ => {}
            }
            dialog.close();
        });
        true
    }

    fn menu(self: &Rc<Self>, web: &WebView, usual: &ContextMenu, hit: &HitTestResult) -> bool {
        let link = if hit.context_is_link() { text(hit.link_uri()) } else { String::new() };
        let inspect = usual.items().into_iter().find(|i| i.stock_action() == ContextMenuAction::InspectElement).and_then(|i| i.gaction());
        let touched = Touched { link, field: hit.context_is_editable(), text: String::new(), inspect };
        let (this, touched) = (self.clone(), Cell::new(Some(touched)));
        let chosen = "const e = document.activeElement, f = /^(INPUT|TEXTAREA)$/.test(e?.tagName) && e.type !== 'password' && e.selectionStart !== null;
            return String(f ? e.value.slice(e.selectionStart, e.selectionEnd) : getSelection());";
        web.call_async_javascript_function(chosen, None, Some("own"), None, None::<&gio::Cancellable>, move |got| {
            if let Some(mut touched) = touched.take() {
                touched.text = words(got).unwrap_or_default();
                this.tell(Said::Menu(touched));
            }
        });
        true
    }

    /// WebKit would open this address on this computer, though the page belongs to a server.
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
}

impl View {
    /// May pages connect directly from now on? It counts for every page that is loaded after this. See `Site::calls`.
    pub fn calls(&self, on: bool) {
        if let Some(settings) = webkit6::prelude::WebViewExt::settings(&self.web) {
            switch(&settings, on);
        }
        if let Some(listener) = &self.listener {
            listener.recipe.calls.set(on);
        }
    }

    pub fn page(main: Main, site: &Site, said: Rc<dyn Fn(Said)>) -> Self {
        Self::site(main, site, Recipe::of(site), said)
    }

    pub(super) fn site(main: Main, site: &Site, recipe: Recipe, said: Hear) -> Self {
        let (control, session): (_, &NetworkSession) = (recipe.control(), &site.profile.0);
        let web = WebView::builder().network_session(session).user_content_manager(&control).settings(&recipe.settings()).build();
        Self::wired(main, web, &control, said, site.guard.as_ref().map(|g: &Guard| g.mark.clone()), site.may.clone(), recipe)
    }

    fn wired(main: Main, web: WebView, control: &UserContentManager, said: Hear, mark: Option<(String, String)>, may: May, recipe: Recipe) -> Self {
        let listener = Listener::new(main, &web, control, said, mark, may, recipe);
        let mut view = Self::around(main, web);
        view.ground(1.);
        view.watch_touches();
        view.listener = Some(listener);
        view
    }

    /// Gives the page other scripts from its next address on.
    pub(super) fn rescript(&self, open: &[&str], beside: &[&str], teller: Option<Teller>) {
        let Some(control) = self.web.user_content_manager() else { return };
        control.remove_all_scripts();
        script(&control, hands::CONSOLE, None, true);
        for (text, world, everywhere) in teller.into_iter().flat_map(tells) {
            script(&control, &text, world, everywhere);
        }
        for text in open {
            script(&control, text, None, true);
        }
        script(&control, DEAF, Some(BESIDE), true);
        for text in beside {
            script(&control, text, Some(BESIDE), true);
        }
    }

    /// From now on `said` hears what this page tells. For a page that another one opened.
    pub fn hear(&self, said: Rc<dyn Fn(Said)>) {
        if let Some(listener) = &self.listener {
            listener.said.replace(said);
        }
    }

    /// Marks all places with this text and goes to the next one. The answer is `Said::Found`.
    pub fn find(&self, words: &str, back: bool) {
        let Some((find, listener)) = self.web.find_controller().zip(self.listener.as_ref()) else { return };
        let same = listener.finding.borrow().words == words && listener.finding.borrow().of > 0;
        if same {
            {
                let mut f = listener.finding.borrow_mut();
                f.at = match (back, f.at) {
                    (true, at) if at > 1 => at - 1,
                    (true, _) => f.of,
                    (false, at) if at < f.of => at + 1,
                    (false, _) => 1,
                };
            }
            if back {
                find.search_previous()
            } else {
                find.search_next()
            }
            let (at, of) = (listener.finding.borrow().at, listener.finding.borrow().of);
            return listener.tell(Said::Found { at, of });
        }
        listener.finding.replace(Finding { words: words.into(), at: usize::from(!back), of: 0 });
        let how = FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND | if back { FindOptions::BACKWARDS } else { FindOptions::NONE };
        find.search(words, how.bits(), 1000);
    }

    pub fn find_done(&self) {
        if let Some((find, listener)) = self.web.find_controller().zip(self.listener.as_ref()) {
            listener.finding.take();
            find.search_finish();
        }
    }

    /// Lets the page itself draw a picture 32 points wide and high, and gives it as a PNG in base64. A picture of a few kilobytes can unpack to gigabytes: if that goes
    /// wrong, it goes wrong there and not in the app. The answer comes from the page, so it proves nothing.
    pub fn draw_small(&self, kind: &str, bytes: &[u8], done: impl Fn(Option<String>) + 'static) {
        let with = glib::VariantDict::new(None);
        with.insert("data", glib::base64_encode(bytes).to_string());
        with.insert("type", kind.to_string());
        self.web.call_async_javascript_function(SMALL, Some(&with.end()), Some("small"), None, None::<&gio::Cancellable>, move |got| done(words(got).ok()));
    }

    pub fn title(&self) -> String {
        text(self.web.title())
    }

    pub fn address(&self) -> String {
        text(self.web.uri())
    }

    pub fn loading(&self) -> bool {
        self.web.is_loading()
    }

    pub fn can_back(&self) -> bool {
        self.web.can_go_back()
    }

    pub fn can_forward(&self) -> bool {
        self.web.can_go_forward()
    }

    pub fn back(&self) {
        self.web.go_back();
    }

    pub fn forward(&self) {
        self.web.go_forward();
    }

    pub fn reload(&self, everything: bool) {
        if everything { self.web.reload_bypass_cache() } else { self.web.reload() }
    }

    pub fn stop(&self) {
        self.web.stop_loading();
    }
}
