//! One page. The app's own pages come from a fixed list of files, and only they get a bridge to the app.
use super::{
    Layer, Main, menu,
    page::Listener,
    profile::World,
    run::{soon, text, yes},
    scene::{Node, What},
    web::{Live, OWN, Web},
};
use crate::common::{MOST, Own, inside, part};
use serde_json::{Value, json};
use std::{borrow::Cow, rc::Rc};
use webview2_com::{
    ContentLoadingEventHandler, ContextMenuRequestedEventHandler, DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY,
        COREWEBVIEW2_PROCESS_KIND_BROWSER, COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_RENDERER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, ICoreWebView2, ICoreWebView2_4, ICoreWebView2_11, ICoreWebView2_22, ICoreWebView2Environment8,
        ICoreWebView2NavigationStartingEventArgs, ICoreWebView2Settings3, ICoreWebView2Settings4, ICoreWebView2Settings5, ICoreWebView2Settings6,
        ICoreWebView2Settings8, ICoreWebView2WebResourceRequestedEventArgs,
    },
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, PermissionRequestedEventHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler,
};
use windows::{
    Win32::UI::Shell::SHCreateMemStream,
    core::{Error, HSTRING, Interface, Result as Outcome},
};

/// The page waits for this answer. If it is dropped, the page gets an empty one.
pub struct Reply(Option<Box<dyn FnOnce(bool, &str)>>);

impl Reply {
    /// The way gets whether it went well, and the words.
    pub(super) fn new(way: impl FnOnce(bool, &str) + 'static) -> Self {
        Self(Some(Box::new(way)))
    }

    pub fn send(mut self, text: &str) {
        self.give(true, text);
    }

    /// The page's promise fails with this reason.
    pub fn refuse(mut self, why: &str) {
        self.give(false, why);
    }

    fn give(&mut self, well: bool, text: &str) {
        if let Some(way) = self.0.take() {
            way(well, text);
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.give(true, "");
    }
}

/// What our pages talk to the app with, as on the other systems. Every document counts from another number, so that no late answer reaches the wrong one.
const BRIDGE: &str = "if (self !== top) throw null;
(() => { const way = chrome.webview, waits = new Map(); let n = Math.floor(Math.random() * 1e12);
  way.addEventListener('message', e => { const [id, well, text] = JSON.parse(e.data), w = waits.get(id); waits.delete(id); w?.[well ? 0 : 1](well ? text : new Error(text)); });
  globalThis.webkit = { messageHandlers: { app: { postMessage: text => new Promise((yes, no) => { waits.set(++n, [yes, no]); way.postMessage(JSON.stringify([n, String(text)])); }) } } };
})();";

/// The host and the path of app://host/path
fn parts(address: &str) -> Option<(&str, &str)> {
    let rest = address.strip_prefix("app://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(rest.split_once('/').unwrap_or((rest, "")))
}

/// With %20 and the like turned back into what they stand for.
pub(super) fn plain(path: &str) -> String {
    let (bytes, mut out, mut i) = (path.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let code = (bytes[i] == b'%').then(|| path.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| path.into())
}

fn answer(live: &Live, own: &Own, args: &ICoreWebView2WebResourceRequestedEventArgs) -> Outcome<()> {
    unsafe {
        let request = args.Request()?;
        let (address, get) = (text(|t| request.Uri(t)), text(|t| request.Method(t)) == "GET");
        let file = parts(&address).filter(|_| get).and_then(|(host, path)| {
            let path = plain(path);
            match &own.frame {
                _ if host == own.host => (own.files)(&path),
                Some((framed, files)) if host == *framed => files(&path),
                _ => own.beside.as_ref().and_then(|f| f(host, &path)).filter(|f| f.kind.starts_with("image/")),
            }
        });
        let (mut code, kind, bytes) = file.map_or((404, "text/plain", Cow::Borrowed(&[][..])), |f| (200, f.kind, f.bytes));
        let range = request.Headers().map(|h| text(|t| h.GetHeader(&HSTRING::from("Range"), t))).unwrap_or_default();
        let whole = bytes.len();
        let (mut fields, mut some) = (String::new(), &bytes[..]);
        if code == 200
            && let Some((from, to)) = part(&range, whole)
        {
            code = 206;
            fields = format!("Content-Range: bytes {from}-{}/{whole}\r\n", to - 1);
            some = &bytes[from..to];
        }
        // Where there may be no frames, there is no way to one either.
        let frames = if own.frame.is_some() { "" } else { "; frame-src 'none'" };
        fields += &format!(
            "Content-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Security-Policy: {}{frames}",
            some.len(),
            inside(kind)
        );
        let body = SHCreateMemStream(Some(some)).ok_or_else(Error::empty)?;
        let word = if code == 404 { "Not Found" } else { "OK" };
        let response = live.env.CreateWebResourceResponse(&body, code, &HSTRING::from(word), &HSTRING::from(fields))?;
        args.SetResponse(&response)
    }
}

/// What every page of ours and of others is without: the engine's own menus, bars, helpers and reports.
pub(super) fn bare(core: &ICoreWebView2, menus: bool) -> Outcome<()> {
    unsafe {
        let s = core.Settings()?;
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsZoomControlEnabled(false)?;
        s.SetIsBuiltInErrorPageEnabled(false)?;
        s.SetAreDefaultScriptDialogsEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(menus)?;
        s.SetAreHostObjectsAllowed(false)?;
        s.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
        let forms = s.cast::<ICoreWebView2Settings4>()?;
        forms.SetIsPasswordAutosaveEnabled(false)?;
        forms.SetIsGeneralAutofillEnabled(false)?;
        s.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(true)?;
        s.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(true)?;
        // It would send the addresses that are opened to Microsoft.
        s.cast::<ICoreWebView2Settings8>()?.SetIsReputationCheckingRequired(false)
    }
}

pub struct View {
    pub(super) web: Rc<Web>,
    pub(super) listener: Option<Rc<Listener>>,
    /// Holds the page and what lies over it.
    pub(super) outer: Node,
}

fn get_ready(web: &Rc<Web>, live: &Live, own: &Rc<Own>) -> Outcome<()> {
    let (core, host, mut token) = (&live.core, own.host, 0);
    let frame = own.frame.as_ref().map(|f| f.0);
    let ours = move |address: &str| parts(address).is_some_and(|p| p.0 == host);
    unsafe {
        bare(core, false)?;
        core.cast::<ICoreWebView2_22>()?.AddWebResourceRequestedFilterWithRequestSourceKinds(
            &HSTRING::from("app://*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
        let (me, mine) = (Rc::downgrade(web), own.clone());
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| match (me.upgrade().and_then(|w| w.live()), args) {
                (Some(live), Some(args)) => answer(&live, &mine, &args),
                _ => Ok(()),
            })),
            &mut token,
        )?;
        // One of our pages never goes elsewhere.
        let stays = |ok: Box<dyn Fn(&str) -> bool>| {
            NavigationStartingEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2NavigationStartingEventArgs>| match args {
                Some(args) if !ok(&text(|t| args.Uri(t))) => args.SetCancel(true),
                _ => Ok(()),
            }))
        };
        core.add_NavigationStarting(&stays(Box::new(ours)), &mut token)?;
        core.add_FrameNavigationStarting(&stays(Box::new(move |a| parts(a).is_some_and(|p| Some(p.0) == frame))), &mut token)?;
        core.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetHandled(true)))), &mut token)?;
        core.cast::<ICoreWebView2_4>()?
            .add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetCancel(true)))), &mut token)?;
        core.cast::<ICoreWebView2_11>()?
            .add_ContextMenuRequested(&ContextMenuRequestedEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetHandled(true)))), &mut token)?;
        core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                args.PermissionKind(&mut kind)?;
                // Pasting into the terminal.
                let ok = kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ;
                args.SetState(if ok { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
            })),
            &mut token,
        )?;
        let (me, heard) = (Rc::downgrade(web), own.heard.clone());
        // Only the outermost frame is heard here.
        core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let (Some(web), Some(args)) = (me.upgrade(), args) else { return Ok(()) };
                if !ours(&text(|t| args.Source(t))) {
                    return Ok(());
                }
                let said: Value = serde_json::from_str(&text(|t| args.TryGetWebMessageAsString(t))).unwrap_or_default();
                let (Some(id), Some(words)) = (said[0].as_i64(), said[1].as_str().map(str::to_string)) else { return Ok(()) };
                let back = Rc::downgrade(&web);
                let reply = Reply::new(move |well, text| {
                    if let Some(live) = back.upgrade().and_then(|w| w.live()) {
                        let _ = live.core.PostWebMessageAsString(&HSTRING::from(json!([id, well, text]).to_string()));
                    }
                });
                if words.len() <= MOST {
                    let heard = heard.clone();
                    soon(web.main, move |_| heard(words, reply));
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    web.hear(OWN, |web, _, said| _ = web.heard_key(&said));
    let came = Rc::downgrade(web);
    let came = ContentLoadingEventHandler::create(Box::new(move |_, _| {
        if let Some(web) = came.upgrade() {
            web.came();
        }
        Ok(())
    }));
    unsafe { live.core.add_ContentLoading(&came, &mut 0)? };
    web.script(live, BRIDGE, None);
    web.script(live, &format!("if (self !== top) throw null;\n{}", own.script), None);
    Ok(())
}

impl View {
    /// One of the app's own pages. It never touches the network and keeps nothing.
    pub fn own(main: Main, own: Own) -> Self {
        let own = Rc::new(own);
        let address = format!("app://{}/index.html", own.host);
        let web = Web::new(main, World::ours(), (0, 0), move |web, live| {
            if let Err(e) = get_ready(web, live, &own) {
                eprintln!("a page of the app is not ready: {e}");
            }
        });
        let view = Self::around(web, None);
        view.load(&address);
        view
    }

    pub(super) fn around(web: Rc<Web>, listener: Option<Rc<Listener>>) -> Self {
        let outer = Node::new(What::Group).expect("something to draw on");
        outer.add(&web.node);
        Self { web, listener, outer }
    }

    pub fn load(&self, address: &str) {
        if let Some(listener) = &self.listener {
            if listener.stops(address) {
                return;
            }
            listener.sends(address);
        }
        let (address, listener) = (address.to_string(), self.listener.clone());
        self.web.when(move |_, live| {
            if let Err(e) = unsafe { live.core.Navigate(&HSTRING::from(&address)) }
                && let Some(listener) = listener
            {
                listener.unable(&address, &e.message());
            }
        });
    }

    /// The processes that work for this view, for measuring: its page, drawing, and the network, which is the engine itself here.
    pub fn processes(&self) -> [i32; 3] {
        let mut found = [0; 3];
        let Some(env) = self.web.live().and_then(|l| l.env.cast::<ICoreWebView2Environment8>().ok()) else { return found };
        unsafe {
            let (Ok(all), mut count) = (env.GetProcessInfos(), 0) else { return found };
            let _ = all.Count(&mut count);
            for one in (0..count).filter_map(|i| all.GetValueAtIndex(i).ok()) {
                let (mut pid, mut kind) = (0, Default::default());
                if one.ProcessId(&mut pid).is_ok() && one.Kind(&mut kind).is_ok() {
                    match kind {
                        COREWEBVIEW2_PROCESS_KIND_RENDERER => found[0] = pid,
                        COREWEBVIEW2_PROCESS_KIND_GPU => found[1] = pid,
                        COREWEBVIEW2_PROCESS_KIND_BROWSER => found[2] = pid,
                        _ => {}
                    }
                }
            }
        }
        found
    }

    /// Runs a script and does not wait for it.
    pub fn script(&self, words: &str) {
        let words = HSTRING::from(words);
        self.web.when(move |_, live| {
            let _ = unsafe { live.core.ExecuteScript(&words, None) };
        });
    }

    /// Runs a script and gives its result as JSON, or why it failed. The script must end in a value.
    pub fn ask(&self, words: &str, done: impl Fn(Result<String, String>) + 'static) {
        self.web.eval(None, format!("JSON.stringify(({words}\n)) ?? 'null'"), false, done);
    }

    /// The page goes on working while nobody sees it.
    pub fn awake(&self, yes: bool) {
        self.web.awake(yes);
    }

    /// Makes the page bigger or smaller by this factor, or gives it its own size back.
    pub fn zoom(&self, by: Option<f64>) {
        self.web.zoom(by.map_or(1., |f| (self.web.zoomed() * f).clamp(0.25, 5.)));
    }

    /// A PNG of what the page shows, also when it is hidden or covered.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        self.web.picture(None, move |got, _| done(got.and_then(|p| p.file(None))));
    }

    /// This page is a terminal, where copying and pasting have other keys.
    pub fn keeps_keys(&self) {
        menu::keeps(self.web.node.id(), true);
    }

    pub(super) fn is(&self, f: impl FnOnce(&ICoreWebView2, *mut windows::core::BOOL) -> Outcome<()>) -> bool {
        self.web.live().is_some_and(|live| yes(|b| f(&live.core, b)))
    }
}

impl Layer for View {
    fn outer(&self) -> &Node {
        &self.outer
    }

    fn inner(&self) -> Option<Rc<Web>> {
        Some(self.web.clone())
    }
}

impl Drop for View {
    fn drop(&mut self) {
        menu::keeps(self.web.node.id(), false);
        self.outer.leave();
        self.web.settle(None);
        // Nothing may hold on to the page now, or it would go on out of sight.
        self.web.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_addresses_of_our_own() {
        assert_eq!(parts("app://desk/a%20b.js?x#y"), Some(("desk", "a%20b.js")));
        assert_eq!(parts("https://desk/"), None);
        assert_eq!((&*plain("a%20b%2"), &*plain("%C3%A9"), &*plain("%ff")), ("a b%2", "é", "%ff"));
    }
}
