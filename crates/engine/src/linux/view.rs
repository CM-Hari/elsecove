//! One page. The app's own pages come from a fixed list of files, and only they get a bridge to the app.
use super::{Layer, Main, menu, page::Listener, run::soon, stage, stage::Stage};
use crate::common::{Own, inside};
use gtk::{gdk, gio, glib, prelude::*};
use std::{borrow::Cow, cell::RefCell, rc::Rc};
use webkit6::{
    NetworkSession, PolicyDecisionType, ScriptMessageReply, SnapshotOptions, SnapshotRegion, URISchemeRequest, URISchemeResponse, UserContentInjectedFrames,
    UserContentManager, UserScript, UserScriptInjectionTime, WebContext, WebView, prelude::*,
};

/// The page waits for this answer. If it is dropped, the page gets an empty one.
pub struct Reply(Option<(ScriptMessageReply, jsc::Context)>);

impl Reply {
    pub(super) fn new(way: &ScriptMessageReply, asked: &jsc::Value) -> Self {
        Self(asked.context().map(|c| (way.clone(), c)))
    }

    pub fn send(mut self, text: &str) {
        self.give(text);
    }

    /// The page's promise fails with this reason.
    pub fn refuse(mut self, why: &str) {
        if let Some((way, _)) = self.0.take() {
            way.return_error_message(why);
        }
    }

    fn give(&mut self, text: &str) {
        if let Some((way, context)) = self.0.take() {
            way.return_value(&jsc::Value::new_string(&context, Some(text)));
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.give("");
    }
}

thread_local! {
    /// The world of the app's own pages. No website is ever opened in it.
    static OWN: WebContext = ours();
    static DESKS: RefCell<Vec<(glib::WeakRef<WebView>, Own)>> = const { RefCell::new(Vec::new()) };
}

fn ours() -> WebContext {
    let context = WebContext::new();
    if let Some(rules) = context.security_manager() {
        rules.register_uri_scheme_as_secure("app");
    }
    context.register_uri_scheme("app", answer);
    context
}

fn desk_of(web: &WebView) -> Option<Own> {
    DESKS.with_borrow(|all| all.iter().find(|(w, _)| w.upgrade().as_ref() == Some(web)).map(|(_, own)| own.clone()))
}

/// The host and the path of app://host/path
fn parts(address: &str) -> Option<(&str, &str)> {
    let rest = address.strip_prefix("app://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(rest.split_once('/').unwrap_or((rest, "")))
}

fn answer(request: &URISchemeRequest) {
    let address = request.uri().map(|u| u.to_string()).unwrap_or_default();
    let get = request.http_method().is_none_or(|m| m == "GET");
    let file = request.web_view().and_then(|w| desk_of(&w)).zip(parts(&address)).filter(|_| get).and_then(|(own, (host, path))| {
        let path = glib::Uri::unescape_string(path, None::<&str>).map_or_else(|| path.to_string(), |p| p.to_string());
        if host == own.host { (own.files)(&path) } else { own.beside.as_ref().and_then(|f| f(host, &path)).filter(|f| f.kind.starts_with("image/")) }
    });
    let (code, kind, bytes) = file.map_or((404, "text/plain", Cow::Borrowed(&[][..])), |f| (200, f.kind, f.bytes));
    let length = i64::try_from(bytes.len()).unwrap_or(-1);
    let body = match bytes {
        Cow::Borrowed(b) => glib::Bytes::from_static(b),
        Cow::Owned(b) => glib::Bytes::from_owned(b),
    };
    let response = URISchemeResponse::new(&gio::MemoryInputStream::from_bytes(&body), length);
    response.set_status(code, None);
    // Nobody says here which frame a message comes from. So there are no frames.
    let rules = format!("{}; frame-src 'none'", inside(kind));
    let kind = format!("{kind}; charset=utf-8");
    response.set_content_type(&kind);
    let fields = soup::MessageHeaders::new(soup::MessageHeadersType::Response);
    // WebKit forgets the type above when there are fields, so it is said here again.
    for (name, value) in [("Content-Type", &*kind), ("X-Content-Type-Options", "nosniff"), ("Cache-Control", "no-store"), ("Content-Security-Policy", &rules)] {
        fields.append(name, value);
    }
    response.set_http_headers(fields);
    request.finish_with_response(&response);
}

pub struct View {
    pub(super) web: WebView,
    pub(super) listener: Option<Rc<Listener>>,
    /// Holds the page and what lies over it.
    pub(super) outer: Stage,
}

pub(super) fn script(control: &UserContentManager, text: &str, world: Option<&str>, everywhere: bool) {
    let (frames, start) = (if everywhere { UserContentInjectedFrames::AllFrames } else { UserContentInjectedFrames::TopFrame }, UserScriptInjectionTime::Start);
    control.add_script(&match world {
        Some(world) => UserScript::for_world(text, frames, start, world, &[], &[]),
        None => UserScript::new(text, frames, start, &[], &[]),
    });
}

impl View {
    /// One of the app's own pages. It never touches the network and keeps nothing.
    pub fn own(main: Main, own: Own) -> Self {
        let (host, heard, control) = (own.host, own.heard.clone(), UserContentManager::new());
        control.register_script_message_handler_with_reply("app", None);
        script(&control, &own.script, None, false);
        let web: WebView = OWN
            .with(|context| WebView::builder().web_context(context).network_session(&NetworkSession::new_ephemeral()).user_content_manager(&control).build());
        DESKS.with_borrow_mut(|all| {
            all.retain(|(w, _)| w.upgrade().is_some());
            all.push((web.downgrade(), own));
        });
        let ours = move |address: Option<glib::GString>| address.as_deref().and_then(parts).is_some_and(|p| p.0 == host);
        // One of our pages never goes elsewhere.
        web.connect_decide_policy(move |_, decision, kind| {
            let ok = match kind {
                PolicyDecisionType::NavigationAction => {
                    let to = decision.downcast_ref::<webkit6::NavigationPolicyDecision>().and_then(|d| d.navigation_action()).and_then(|a| a.request());
                    ours(to.and_then(|r| r.uri()))
                }
                PolicyDecisionType::Response => true,
                _ => false,
            };
            if ok {
                decision.use_()
            } else {
                decision.ignore()
            }
            true
        });
        web.connect_context_menu(|_, _, _| true);
        let page = web.downgrade();
        control.connect_script_message_with_reply_received(Some("app"), move |_, words, reply| {
            let reply = Reply::new(reply, words);
            if words.is_string() && page.upgrade().is_some_and(|w| ours(w.uri())) {
                heard(words.to_str().into(), reply);
            }
            true
        });
        let view = Self::around(main, web);
        view.web.set_background_color(&gdk::RGBA::TRANSPARENT);
        view.load(&format!("app://{host}/index.html"));
        view
    }

    pub(super) fn around(_: Main, web: WebView) -> Self {
        let outer = Stage::new();
        outer.add(&web);
        if let Some(settings) = WebViewExt::settings(&web) {
            settings.set_enable_developer_extras(true);
            settings.set_enable_smooth_scrolling(true);
        }
        // For this gesture WebKit keeps a picture of the page that is left. It takes the whole app down if the page is in no window then, such as a tab that was opened behind the others.
        let swipes = |web: &WebView, on: bool| {
            if let Some(settings) = WebViewExt::settings(web) {
                settings.set_enable_back_forward_navigation_gestures(on);
            }
        };
        web.connect_realize(move |web| swipes(web, true));
        web.connect_unrealize(move |web| swipes(web, false));
        Self { web, listener: None, outer }
    }

    /// What is behind a page that has not drawn anything yet, from black (0) to white (1).
    pub(super) fn ground(&self, bright: f64) {
        let b = bright as f32;
        self.web.set_background_color(&gdk::RGBA::new(b, b, b, 1.));
    }

    pub fn load(&self, address: &str) {
        if let Some(listener) = &self.listener {
            if listener.stops(address) {
                return;
            }
            listener.sends(address);
        }
        self.web.load_uri(address);
    }

    /// Saves what is at an address, the way the page itself would. It is told as `Said::File`.
    pub fn save(&self, address: &str) {
        if let Some(download) = self.web.download_uri(address) {
            super::page::saves(&download);
        }
    }

    /// The processes that work for this view, for measuring: its page, drawing, and the network. WebKit names only the last one here.
    pub fn processes(&self) -> [i32; 3] {
        let network = self.web.network_session().map_or(0, |s| super::Profile(s).network());
        [0, 0, network]
    }

    /// Runs a script and does not wait for it.
    pub fn script(&self, text: &str) {
        self.web.evaluate_javascript(text, None, None, None::<&gio::Cancellable>, |_| {});
    }

    /// Runs a script and gives its result as JSON, or why it failed. The script must end in a value.
    pub fn ask(&self, text: &str, done: impl Fn(Result<String, String>) + 'static) {
        let text = format!("JSON.stringify(({text})) ?? 'null'");
        self.web.evaluate_javascript(&text, None, None, None::<&gio::Cancellable>, move |got| done(words(got)));
    }

    /// WebKit rests by itself when its window cannot be seen, and nobody can stop it here.
    pub fn awake(&self, _: bool) {}

    /// Makes the page bigger or smaller by this factor, or gives it its own size back.
    pub fn zoom(&self, by: Option<f64>) {
        self.web.set_zoom_level(by.map_or(1., |f| (self.web.zoom_level() * f).clamp(0.25, 5.)));
    }

    /// A PNG of what the page shows, also when it is hidden or covered.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        self.web.snapshot(SnapshotRegion::Visible, SnapshotOptions::TRANSPARENT_BACKGROUND, None::<&gio::Cancellable>, move |got| {
            done(got.ok().map(|t| t.save_to_png_bytes().to_vec()));
        });
    }

    /// This page is a terminal, where copying and pasting have other keys.
    pub fn keeps_keys(&self) {
        menu::keeps(self.web.as_ptr() as usize, true);
    }
}

pub(super) fn words(got: Result<jsc::Value, glib::Error>) -> Result<String, String> {
    match got {
        Ok(v) if v.is_string() => Ok(v.to_str().into()),
        Ok(_) => Err("no answer".into()),
        Err(e) => Err(e.message().into()),
    }
}

impl Layer for View {
    fn outer(&self) -> &gtk::Widget {
        self.outer.upcast_ref()
    }

    fn inner(&self) -> Option<gtk::Widget> {
        Some(self.web.clone().upcast())
    }
}

impl Drop for View {
    fn drop(&mut self) {
        menu::keeps(self.web.as_ptr() as usize, false);
        self.forget_touches();
        stage::leave(self.outer.upcast_ref());
        self.web.stop_loading();
        // Nothing may hold on to the page now, or it would go on out of sight. It may be in the middle of telling something, so it goes on the next turn.
        if let Some(main) = Main::new() {
            let (web, outer) = (self.web.clone(), self.outer.clone());
            soon(main, move |_| {
                outer.remove(&web);
                web.try_close();
                drop(web);
            });
        }
    }
}
