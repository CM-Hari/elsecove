//! Where pages keep their logins and storage. Each space has its own, so one server's pages never see another's.
use super::{Main, later, page};
use gtk::{gio, glib, glib::prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs, io,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use webkit6::{CookiePersistentStorage, NetworkProxyMode, NetworkProxySettings, NetworkSession};

pub struct Profile(pub(super) NetworkSession);

thread_local! {
    static BASE: RefCell<PathBuf> = RefCell::default();
    /// Two sessions must never share a folder, so there is one for each id.
    static OPEN: RefCell<HashMap<[u8; 16], glib::WeakRef<NetworkSession>>> = RefCell::default();
    static NETWORK: Cell<i32> = const { Cell::new(0) };
}

/// Lasting profiles are kept in this folder.
pub fn keep_in(_: Main, folder: PathBuf) {
    BASE.set(folder);
}

fn folder(id: [u8; 16]) -> PathBuf {
    BASE.with_borrow(|b| b.join(id.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

fn fresh(session: NetworkSession) -> NetworkSession {
    // Each view decides about certificates, and hears of its own downloads.
    if let Some(data) = session.website_data_manager() {
        data.set_favicons_enabled(true);
    }
    session.connect_download_started(|_, d| page::saves(d));
    session
}

fn lasting(id: [u8; 16]) -> NetworkSession {
    if let Some(there) = OPEN.with_borrow(|o| o.get(&id).and_then(glib::WeakRef::upgrade)) {
        return there;
    }
    let place = folder(id);
    let (data, cache) = (place.join("data"), place.join("cache"));
    for f in [&data, &cache] {
        let _ = fs::create_dir_all(f);
    }
    private(&place);
    let session = fresh(NetworkSession::new(Some(&data.to_string_lossy()), Some(&cache.to_string_lossy())));
    if let Some(cookies) = session.cookie_manager() {
        cookies.set_persistent_storage(&data.join("cookies").to_string_lossy(), CookiePersistentStorage::Sqlite);
    }
    OPEN.with_borrow_mut(|o| o.insert(id, session.downgrade()));
    session
}

/// Only for you: there are logins in it.
fn private(place: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(place, fs::Permissions::from_mode(0o700));
}

impl Profile {
    /// Kept on disk. The same id always gives the same profile.
    pub fn lasting(_: Main, id: [u8; 16]) -> Self {
        Self(lasting(id))
    }

    /// Deletes everything that a lasting profile kept on this computer. While a page still uses it, this is tried again for a while.
    pub fn forget(main: Main, id: [u8; 16], done: impl Fn(Result<(), String>) + Send + Sync + 'static) {
        try_to_forget(main, id, 10, Arc::new(done));
    }

    /// Gone when the app ends.
    pub fn passing(_: Main) -> Self {
        Self(fresh(NetworkSession::new_ephemeral()))
    }

    /// Everything these pages load goes through the proxy on this port of this computer, localhost too. Without an id it is gone when the app ends.
    pub fn through(main: Main, id: Option<[u8; 16]>, port: u16) -> Option<Self> {
        let profile = id.map_or_else(|| Self::passing(main), |id| Self(lasting(id)));
        // Without a list of exceptions nothing goes around it.
        let way = NetworkProxySettings::new(Some(&format!("http://127.0.0.1:{port}")), &[]);
        profile.0.set_proxy_settings(NetworkProxyMode::Custom, Some(&way));
        Some(profile)
    }

    /// The cookies that belong to an address, also those that scripts may not see, as they stand in a request.
    pub fn cookies(&self, address: &str, done: impl Fn(String) + 'static) {
        let Some(jar) = self.0.cookie_manager() else { return done(String::new()) };
        jar.cookies(address, None::<&gio::Cancellable>, move |all| {
            let text = |s: Option<glib::GString>| s.map(|s| s.to_string()).unwrap_or_default();
            let all: Vec<String> = all.unwrap_or_default().into_iter().map(|mut c| format!("{}={}", text(c.name()), text(c.value()))).collect();
            done(all.join("; "));
        });
    }

    /// Keeps cookies from the Set-Cookie headers of an answer from this address.
    pub fn set_cookies(&self, address: &str, headers: &[String]) {
        let Some((jar, from)) = self.0.cookie_manager().zip(glib::Uri::parse(address, glib::UriFlags::NONE).ok()) else { return };
        for header in headers {
            if let Some(cookie) = soup::Cookie::parse(header, Some(&from)) {
                jar.add_cookie(&cookie, None::<&gio::Cancellable>, |_| {});
            }
        }
    }

    /// The process that makes the connections of this app's pages, or 0 when none is running.
    pub fn network(&self) -> i32 {
        let known = NETWORK.get();
        if known > 0 && is_network(known) {
            return known;
        }
        let me = std::process::id() as i32;
        let all = fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok());
        let found = all.into_iter().find(|p| is_network(*p) && above(*p, me)).unwrap_or(0);
        NETWORK.set(found);
        found
    }
}

/// The kernel keeps only the first 15 letters of a name.
fn is_network(pid: i32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|n| n.trim() == "WebKitNetworkPr")
}

/// Whether this app has started it, itself or through something else.
fn above(pid: i32, me: i32) -> bool {
    let mut now = pid;
    for _ in 0..4 {
        let Ok(text) = fs::read_to_string(format!("/proc/{now}/stat")) else { return false };
        // The name in brackets may have spaces in it. After it come the state and the parent.
        let Some(parent) = text.rsplit_once(") ").and_then(|t| t.1.split(' ').nth(1)?.parse().ok()) else { return false };
        if parent == me {
            return true;
        }
        now = parent;
    }
    false
}

fn try_to_forget(_: Main, id: [u8; 16], left: u32, done: Arc<dyn Fn(Result<(), String>) + Send + Sync>) {
    let used = OPEN.with_borrow(|o| o.get(&id).is_some_and(|s| s.upgrade().is_some()));
    let gone = if used { Err(io::Error::other("a page still uses it")) } else { fs::remove_dir_all(folder(id)) };
    match gone {
        Ok(()) => done(Ok(())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => done(Ok(())),
        Err(e) if left == 0 => done(Err(e.to_string())),
        Err(_) => later(Duration::from_millis(700), move |main| try_to_forget(main, id, left - 1, done)),
    }
}
