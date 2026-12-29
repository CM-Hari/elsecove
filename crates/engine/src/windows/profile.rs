//! Where pages keep their logins and storage. Each space has its own, so one server's pages never see another's. The engine runs once for each of them, because the way to
//! the network belongs to all of a running engine.
use super::{
    Main, later,
    run::{root, soon, text, wait},
    web::{Live, Web},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs, io,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::{Duration, Instant},
};
use webview2_com::{
    BrowserProcessExitedEventHandler, CoreWebView2CustomSchemeRegistration, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2CompositionControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_COLOR, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2_2, ICoreWebView2CompositionController, ICoreWebView2ControllerOptions3,
        ICoreWebView2CustomSchemeRegistration, ICoreWebView2Environment, ICoreWebView2Environment5, ICoreWebView2Environment10,
        ICoreWebView2EnvironmentOptions,
    },
};
use windows::{
    Win32::{Foundation::SYSTEMTIME, Networking::WinHttp::WinHttpTimeToSystemTime},
    core::{HSTRING, Interface, PCWSTR},
};

pub struct Profile(pub(super) Rc<World>);

/// What every engine is started with. It reports nothing about itself and looks for no parts of its own to load.
const ALWAYS: &str = "--disable-background-networking --disable-component-update --disable-domain-reliability --dns-prefetch-disable";
/// For the app's own pages: they never touch the network.
const NOWHERE: &str = "--host-resolver-rules=\"MAP * ~NOTFOUND\"";
/// A closed engine needs a moment to let go of its folder.
const PATIENCE: Duration = Duration::from_secs(15);

type Made = Result<(ICoreWebView2Environment, ICoreWebView2CompositionController), String>;
type Ready = Box<dyn FnOnce(Result<ICoreWebView2Environment, String>)>;

/// One running engine, and the folder that it keeps everything in.
pub(super) struct World {
    folder: PathBuf,
    passing: bool,
    args: String,
    env: RefCell<Option<ICoreWebView2Environment>>,
    waiting: RefCell<Vec<Ready>>,
    pid: Cell<u32>,
    views: RefCell<Vec<Weak<Web>>>,
}

thread_local! {
    static BASE: RefCell<PathBuf> = RefCell::default();
    static OPEN: RefCell<HashMap<[u8; 16], Weak<World>>> = RefCell::default();
    static COUNT: Cell<u32> = const { Cell::new(0) };
    static OURS: RefCell<Weak<World>> = const { RefCell::new(Weak::new()) };
    /// Helpers for cookies, which only a page can reach.
    static HELPERS: RefCell<Vec<Rc<Web>>> = const { RefCell::new(Vec::new()) };
}

/// Lasting profiles are kept in this folder.
pub fn keep_in(_: Main, folder: PathBuf) {
    BASE.set(folder);
}

fn folder(id: [u8; 16]) -> PathBuf {
    BASE.with_borrow(|b| b.join(id.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Folders of engines whose logins are not kept. They are empty of anything that belongs to a page, and go when the app that made them has ended.
fn passing_folder() -> PathBuf {
    let (base, me) = (std::env::temp_dir().join("engine-passing"), std::process::id());
    COUNT.set(COUNT.get() + 1);
    if COUNT.get() == 1 {
        let old = base.clone();
        std::thread::spawn(move || {
            for one in fs::read_dir(old).into_iter().flatten().flatten() {
                let pid = one.file_name().to_str().and_then(|n| n.split('-').next()?.parse::<u32>().ok());
                if pid.is_some_and(|p| p != me && !super::sockets::runs(p)) {
                    let _ = fs::remove_dir_all(one.path());
                }
            }
        });
    }
    base.join(format!("{me}-{}", COUNT.get()))
}

impl World {
    fn new(id: Option<[u8; 16]>, args: String) -> Rc<Self> {
        let known = id.and_then(|id| OPEN.with_borrow(|o| o.get(&id)?.upgrade()));
        if let Some(there) = known.filter(|w| w.args == args) {
            return there;
        }
        let world = Rc::new(Self {
            folder: id.map_or_else(passing_folder, folder),
            passing: id.is_none(),
            args,
            env: RefCell::default(),
            waiting: RefCell::default(),
            pid: Cell::new(0),
            views: RefCell::default(),
        });
        if let Some(id) = id {
            OPEN.with_borrow_mut(|o| o.insert(id, Rc::downgrade(&world)));
        }
        world
    }

    /// The world of the app's own pages. No website is ever opened in it.
    pub fn ours() -> Rc<Self> {
        OURS.with_borrow(Weak::upgrade).unwrap_or_else(|| {
            let world = Self::new(None, NOWHERE.into());
            OURS.set(Rc::downgrade(&world));
            world
        })
    }

    pub fn holds(&self, web: &Rc<Web>) {
        self.views.borrow_mut().retain(|w| w.strong_count() > 0);
        self.views.borrow_mut().push(Rc::downgrade(web));
    }

    fn lives(&self) -> Vec<Rc<Web>> {
        self.views.borrow().iter().filter_map(Weak::upgrade).filter(|w| w.live().is_some()).collect()
    }

    /// The number of its process, or 0.
    pub fn browser(&self) -> i32 {
        self.pid.get() as i32
    }

    /// Its process is gone.
    pub fn lost(&self) {
        self.env.take();
        self.pid.set(0);
        self.lives().iter().for_each(|w| w.lost());
    }

    fn ready(self: &Rc<Self>, then: Ready) {
        if let Some(env) = self.env.borrow().clone() {
            return then(Ok(env));
        }
        self.waiting.borrow_mut().push(then);
        if self.waiting.borrow().len() > 1 {
            return;
        }
        let me = self.clone();
        let done = move |got: Result<ICoreWebView2Environment, String>| {
            if let Ok(env) = &got {
                me.env.replace(Some(env.clone()));
                me.watch(env);
            }
            for f in me.waiting.take() {
                f(got.clone());
            }
        };
        let done = Rc::new(RefCell::new(Some(done)));
        let made = unsafe {
            let _ = fs::create_dir_all(&self.folder);
            let options = CoreWebView2EnvironmentOptions::default();
            options.set_additional_browser_arguments(format!("{ALWAYS} {}", self.args));
            // Its reports of a crash stay on this computer.
            options.set_is_custom_crash_reporting_enabled(true);
            options.set_enable_tracking_prevention(false);
            options.set_are_browser_extensions_enabled(false);
            let ours = CoreWebView2CustomSchemeRegistration::new("app".into());
            ours.set_treat_as_secure(true);
            ours.set_has_authority_component(true);
            ours.set_allowed_origins(vec!["app://*".into()]);
            options.set_scheme_registrations(vec![Some(ICoreWebView2CustomSchemeRegistration::from(ours))]);
            let done = done.clone();
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(self.folder.as_path()),
                &ICoreWebView2EnvironmentOptions::from(options),
                &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |how, env| {
                    if let Some(done) = done.take() {
                        done(how.map_err(|e| e.message()).and_then(|()| env.ok_or_else(|| "no engine".into())));
                    }
                    Ok(())
                })),
            )
        };
        if let Err(e) = made
            && let Some(done) = done.take()
        {
            done(Err(e.message()));
        }
    }

    fn watch(self: &Rc<Self>, env: &ICoreWebView2Environment) {
        let me = Rc::downgrade(self);
        let gone = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
            if let Some(world) = me.upgrade()
                && world.lives().is_empty()
            {
                world.lost();
            }
            Ok(())
        }));
        let mut token = 0;
        if let Ok(env) = env.cast::<ICoreWebView2Environment5>() {
            let _ = unsafe { env.add_BrowserProcessExited(&gone, &mut token) };
        }
    }

    /// Makes a new view in this world.
    pub fn view(self: &Rc<Self>, main: Main, ground: COREWEBVIEW2_COLOR, done: impl FnOnce(Made) + 'static) {
        self.try_view(main, ground, Instant::now(), Box::new(done));
    }

    fn try_view(self: &Rc<Self>, main: Main, ground: COREWEBVIEW2_COLOR, since: Instant, done: Box<dyn FnOnce(Made)>) {
        let me = self.clone();
        self.ready(Box::new(move |env| {
            let env = match env {
                Ok(env) => env,
                Err(why) => return done(Err(why)),
            };
            let (world, made, passing) = (me.clone(), env.clone(), me.passing);
            let done = Rc::new(RefCell::new(Some(done)));
            let mine = done.clone();
            let end = move |got: windows::core::Result<Option<ICoreWebView2CompositionController>>| {
                let Some(done) = mine.take() else { return };
                match got {
                    Ok(Some(comp)) => {
                        if let Ok(core) =
                            comp.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller>().and_then(|c| unsafe { c.CoreWebView2() })
                        {
                            let mut pid = 0;
                            let _ = unsafe { core.BrowserProcessId(&mut pid) };
                            world.pid.set(pid);
                        }
                        done(Ok((made, comp)));
                    }
                    // An engine that was started in another way still holds this folder.
                    Err(_) if since.elapsed() < PATIENCE => {
                        world.env.take();
                        wait(main, Duration::from_millis(200), move |main| world.try_view(main, ground, since, done));
                    }
                    Err(e) => done(Err(e.message())),
                    Ok(None) => done(Err("no page".into())),
                }
            };
            let end = Rc::new(RefCell::new(Some(end)));
            let last = end.clone();
            let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |how, comp| {
                if let Some(end) = last.take() {
                    end(how.map(|()| comp));
                }
                Ok(())
            }));
            let ask = || unsafe {
                let env: ICoreWebView2Environment10 = env.cast()?;
                let options = env.CreateCoreWebView2ControllerOptions()?;
                options.SetIsInPrivateModeEnabled(passing)?;
                if let Ok(options) = options.cast::<ICoreWebView2ControllerOptions3>() {
                    options.SetDefaultBackgroundColor(ground)?;
                }
                env.CreateCoreWebView2CompositionControllerWithOptions(root(), &options, &handler)
            };
            if let Err(e) = ask()
                && let Some(end) = end.take()
            {
                end(Err(e));
            }
        }));
    }

    /// Does this with any page of this world, and makes one that nobody sees if there is none.
    fn with_any(self: &Rc<Self>, main: Main, f: impl FnOnce(&Rc<Web>, &Live) + 'static) {
        if let Some(web) = self.lives().first() {
            return web.when(f);
        }
        let web = Web::new(main, self.clone(), (255, 255), |_, _| {});
        web.when(f);
        HELPERS.with_borrow_mut(|h| h.push(web));
        wait(main, Duration::from_secs(10), |_| {
            let old = HELPERS.with_borrow_mut(|h| (!h.is_empty()).then(|| h.remove(0)));
            old.iter().for_each(Web::close);
        });
    }
}

impl Profile {
    /// Kept on disk. The same id always gives the same profile.
    pub fn lasting(_: Main, id: [u8; 16]) -> Self {
        Self(World::new(Some(id), String::new()))
    }

    /// Deletes everything that a lasting profile kept on this computer. While a page still uses it, this is tried again for a while.
    pub fn forget(main: Main, id: [u8; 16], done: impl Fn(Result<(), String>) + Send + Sync + 'static) {
        // Pages that were just closed go on the next turn.
        soon(main, move |main| try_to_forget(main, id, 12, Arc::new(done)));
    }

    /// Gone when the app ends.
    pub fn passing(_: Main) -> Self {
        Self(World::new(None, String::new()))
    }

    /// Everything these pages load goes through the proxy on this port of this computer, localhost too. Without an id it is gone when the app ends.
    pub fn through(_: Main, id: Option<[u8; 16]>, port: u16) -> Option<Self> {
        // Usually localhost goes around every proxy. This rule takes that exception away. What a page may call near home is decided by the proxy, which knows where each address leads,
        // so the engine's own question about it is not needed.
        let way = format!("--proxy-server=http://127.0.0.1:{port} --proxy-bypass-list=<-loopback> --disable-quic --disable-features=LocalNetworkAccessChecks");
        Some(Self(World::new(id, way)))
    }

    /// The cookies that belong to an address, also those that scripts may not see, as they stand in a request.
    pub fn cookies(&self, address: &str, done: impl Fn(String) + 'static) {
        let Some(main) = Main::new() else { return };
        let address = HSTRING::from(address);
        self.0.with_any(main, move |_, live| {
            let handler = GetCookiesCompletedHandler::create(Box::new(move |_, all| {
                let mut out = Vec::new();
                if let Some(all) = all {
                    let mut count = 0;
                    unsafe {
                        let _ = all.Count(&mut count);
                        for i in 0..count {
                            if let Ok(c) = all.GetValueAtIndex(i) {
                                out.push(format!("{}={}", text(|t| c.Name(t)), text(|t| c.Value(t))));
                            }
                        }
                    }
                }
                done(out.join("; "));
                Ok(())
            }));
            let _ = live.core.cast::<ICoreWebView2_2>().and_then(|c| unsafe { c.CookieManager()?.GetCookies(&address, &handler) });
        });
    }

    /// Keeps cookies from the Set-Cookie headers of an answer from this address.
    pub fn set_cookies(&self, address: &str, headers: &[String]) {
        let Some(main) = Main::new().filter(|_| !headers.is_empty()) else { return };
        let all: Vec<Cookie> = headers.iter().filter_map(|h| Cookie::read(address, h)).collect();
        self.0.with_any(main, move |_, live| {
            let Ok(jar) = live.core.cast::<ICoreWebView2_2>().and_then(|c| unsafe { c.CookieManager() }) else { return };
            for c in all {
                let keep = || unsafe {
                    let made = jar.CreateCookie(&HSTRING::from(c.name), &HSTRING::from(c.value), &HSTRING::from(c.domain), &HSTRING::from(c.path))?;
                    made.SetIsHttpOnly(c.hidden)?;
                    made.SetIsSecure(c.secure)?;
                    made.SetSameSite(match c.site.as_str() {
                        "strict" => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
                        "none" => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
                        _ => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
                    })?;
                    if let Some(t) = c.until {
                        made.SetExpires(t)?;
                    }
                    jar.AddOrUpdateCookie(&made)
                };
                let _: windows::core::Result<()> = keep();
            }
        });
    }

    /// The process that makes the connections of this app's pages, or 0 when none is running. A helper of this one makes them, which `owns` knows.
    pub fn network(&self) -> i32 {
        self.0.browser()
    }
}

/// A cookie as a server writes it.
#[derive(Default, Debug, PartialEq)]
struct Cookie {
    name: String,
    value: String,
    domain: String,
    path: String,
    site: String,
    secure: bool,
    hidden: bool,
    /// Seconds since 1970. Without it, it lasts as long as the engine runs.
    until: Option<f64>,
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

/// A day and time as servers write them, in seconds since 1970.
fn moment(words: &str) -> Option<f64> {
    let mut t = SYSTEMTIME::default();
    // Some write the day with lines in it.
    unsafe { WinHttpTimeToSystemTime(&HSTRING::from(words.replace('-', " ")), &mut t) }.ok()?;
    let (y, m, d) = (i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay));
    // Days since 1970, with the year starting in March.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let of = y - era * 400;
    let days = era * 146_097 + of * 365 + of / 4 - of / 100 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some((days * 86400 + i64::from(t.wHour) * 3600 + i64::from(t.wMinute) * 60 + i64::from(t.wSecond)) as f64)
}

impl Cookie {
    fn read(address: &str, header: &str) -> Option<Self> {
        let (scheme, rest) = address.split_once("://")?;
        let (host, path) = rest.split(['?', '#']).next()?.split_once('/').unwrap_or((rest, ""));
        let host = host.rsplit('@').next()?;
        let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? }.to_ascii_lowercase();
        let mut parts = header.split(';');
        let (name, value) = parts.next()?.split_once('=')?;
        // Without a path of its own it belongs to the folder of the address.
        let usual = path.rfind('/').map_or_else(|| "/".into(), |i| format!("/{}", &path[..i]));
        let mut c = Self { name: name.trim().into(), value: value.trim().into(), domain: host.clone(), path: usual, ..Self::default() };
        let mut age = None;
        for part in parts {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let value = value.trim().trim_matches('"');
            match key.trim().to_ascii_lowercase().as_str() {
                "domain" if !value.is_empty() => {
                    let wide = value.trim_start_matches('.').to_ascii_lowercase();
                    // Nobody may set one for somebody else.
                    if host != wide && !host.ends_with(&format!(".{wide}")) {
                        return None;
                    }
                    c.domain = format!(".{wide}");
                }
                "path" if value.starts_with('/') => c.path = value.into(),
                "expires" => c.until = c.until.or(moment(value)),
                "max-age" => age = value.parse::<f64>().ok(),
                "samesite" => c.site = value.to_ascii_lowercase(),
                "secure" => c.secure = true,
                "httponly" => c.hidden = true,
                _ => {}
            }
        }
        c.until = age.map(|a| now() + a).or(c.until);
        (!c.name.is_empty() && (!c.secure || scheme == "https" || crate::common::here_host(&host))).then_some(c)
    }
}

fn try_to_forget(_: Main, id: [u8; 16], left: u32, done: Arc<dyn Fn(Result<(), String>) + Send + Sync>) {
    let used = OPEN.with_borrow(|o| o.get(&id).and_then(Weak::upgrade).is_some_and(|w| w.views.borrow().iter().any(|v| v.strong_count() > 0)));
    let gone = if used { Err(io::Error::other("a page still uses it")) } else { fs::remove_dir_all(folder(id)) };
    match gone {
        Ok(()) => done(Ok(())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => done(Ok(())),
        Err(e) if left == 0 => done(Err(e.to_string())),
        Err(_) => later(Duration::from_millis(700), move |main| try_to_forget(main, id, left - 1, done)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cookies() {
        let read = |h| Cookie::read("http://shop.example:3000/a/b/c?d=/e", h);
        let c = read("id=a=b; Path=/; HttpOnly; SameSite=Strict").unwrap();
        assert_eq!(
            (&*c.name, &*c.value, &*c.path, &*c.domain, &*c.site, c.hidden, c.secure, c.until),
            ("id", "a=b", "/", "shop.example", "strict", true, false, None)
        );
        assert_eq!(read("a=1").unwrap().path, "/a/b");
        assert_eq!(read("a=1; Domain=.example").unwrap().domain, ".example");
        assert_eq!(read("a=1; Domain=other.example"), None);
        assert_eq!(read("a=1; Secure"), None, "not over http");
        assert!(Cookie::read("http://localhost:3000/", "a=1; Secure").is_some());
        assert_eq!(read("a=1; Expires=Thu, 01 Jan 1970 00:00:10 GMT").unwrap().until, Some(10.));
        assert_eq!(read("a=1; expires=Wed, 21-Oct-2026 07:28:00 GMT").unwrap().until, Some(1_792_567_680.));
        assert!(read("a=1; Max-Age=60; Expires=Thu, 01 Jan 1970 00:00:10 GMT").unwrap().until.unwrap() > 1e9);
    }
}
