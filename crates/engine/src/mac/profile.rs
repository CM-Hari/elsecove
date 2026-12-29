//! Where pages keep their logins and storage. Each space has its own, so one server's pages never see another's.
use super::{Main, later};
use block2::RcBlock;
use objc2::{
    AnyThread, MainThreadOnly, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, NSObjectProtocol},
    sel,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSHTTPCookie, NSNumber, NSObject, NSString, NSURL, NSUUID, ns_string};
use objc2_web_kit::WKWebsiteDataStore;
use std::{ptr::NonNull, sync::Arc, time::Duration};

pub struct Profile(pub(super) Retained<WKWebsiteDataStore>);

impl Profile {
    /// Kept on disk. The same id always gives the same profile.
    pub fn lasting(main: Main, id: [u8; 16]) -> Self {
        match uuid(id) {
            Some(id) => Self(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&id, main) }),
            None => Self::passing(main),
        }
    }

    /// Deletes everything that a lasting profile kept on this Mac. WebKit refuses while a page still uses it, so this is tried again for a while.
    pub fn forget(main: Main, id: [u8; 16], done: impl Fn(Result<(), String>) + Send + Sync + 'static) {
        try_to_forget(main, id, 10, Arc::new(done));
    }

    /// Gone when the app ends.
    pub fn passing(main: Main) -> Self {
        Self(unsafe { WKWebsiteDataStore::nonPersistentDataStore(main) })
    }

    /// Everything these pages load goes through the proxy on this port of this Mac, localhost too. Without an id it is gone when the app ends.
    ///
    /// The Mac has no public way to send localhost through a proxy, so this uses calls of WebKit that may change. `None` means that they are not there: then pages
    /// of a server cannot be opened, because they would show this Mac's own localhost instead.
    pub fn through(main: Main, id: Option<[u8; 16]>, port: u16) -> Option<Self> {
        let class = AnyClass::get(c"_WKWebsiteDataStoreConfiguration")?;
        let has = |s| class.instance_method(s).is_some();
        if !has(sel!(initWithIdentifier:))
            || !has(sel!(initNonPersistentConfiguration))
            || !has(sel!(setProxyConfiguration:))
            || <WKWebsiteDataStore as objc2::ClassType>::class().instance_method(sel!(_initWithConfiguration:)).is_none()
        {
            return None;
        }
        let new: Allocated<NSObject> = unsafe { msg_send![class, alloc] };
        let config: Retained<NSObject> = match id {
            Some(id) => unsafe { msg_send![new, initWithIdentifier: &*uuid(id)?] },
            None => unsafe { msg_send![new, initNonPersistentConfiguration] },
        };
        // Nothing may be added here: with any rule about exceptions, even an empty one, localhost goes around the proxy.
        let (host, port, yes) = (NSString::from_str("127.0.0.1"), NSNumber::new_i32(port.into()), NSNumber::new_i32(1));
        let entries: [(&str, &AnyObject); 6] =
            [("HTTPEnable", &yes), ("HTTPProxy", &host), ("HTTPPort", &port), ("HTTPSEnable", &yes), ("HTTPSProxy", &host), ("HTTPSPort", &port)];
        let keys = entries.map(|e| NSString::from_str(e.0));
        let dictionary = NSDictionary::from_slices(&keys.each_ref().map(|k| &**k), &entries.map(|e| e.1));
        let _: () = unsafe { msg_send![&*config, setProxyConfiguration: &*dictionary] };
        let store = WKWebsiteDataStore::alloc(main);
        Some(Self(unsafe { msg_send![store, _initWithConfiguration: &*config] }))
    }

    /// The cookies that belong to an address, also those that scripts may not see, as they stand in a request.
    pub fn cookies(&self, address: &str, done: impl Fn(String) + 'static) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else { return done(String::new()) };
        let part = |s: Option<Retained<NSString>>| s.map(|s| s.to_string()).unwrap_or_default();
        let (host, path, secure) = (part(url.host()), part(url.path()), part(url.scheme()) == "https");
        let path = if path.is_empty() { "/".to_string() } else { path };
        let block = RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| {
            let fits = |c: &NSHTTPCookie| {
                let (domain, under) = (c.domain().to_string(), c.path().to_string());
                let host_fits = domain == host || domain.strip_prefix('.').is_some_and(|d| host == d || host.ends_with(&domain));
                let path_fits = path == under || path.strip_prefix(under.as_str()).is_some_and(|rest| under.ends_with('/') || rest.starts_with('/'));
                host_fits && path_fits && (secure || !c.isSecure())
            };
            let all: Vec<String> = unsafe { all.as_ref() }.iter().filter(|c| fits(c)).map(|c| format!("{}={}", c.name(), c.value())).collect();
            done(all.join("; "));
        });
        unsafe { self.0.httpCookieStore().getAllCookies(&block) };
    }

    /// Keeps cookies from the Set-Cookie headers of an answer from this address.
    pub fn set_cookies(&self, address: &str, headers: &[String]) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else { return };
        for header in headers {
            let fields = NSDictionary::from_slices(&[ns_string!("Set-Cookie")], &[&*NSString::from_str(header)]);
            for cookie in NSHTTPCookie::cookiesWithResponseHeaderFields_forURL(&fields, &url) {
                unsafe { self.0.httpCookieStore().setCookie_completionHandler(&cookie, None) };
            }
        }
    }

    /// The process that makes the connections of this app's pages, or 0 when none is running.
    pub fn network(&self) -> i32 {
        if self.0.respondsToSelector(sel!(_networkProcessIdentifier)) { unsafe { msg_send![&*self.0, _networkProcessIdentifier] } } else { 0 }
    }
}

fn try_to_forget(main: Main, id: [u8; 16], left: u32, done: Arc<dyn Fn(Result<(), String>) + Send + Sync>) {
    let Some(name) = uuid(id) else { return done(Err("no such profile".into())) };
    let block = RcBlock::new(move |error: *mut NSError| match unsafe { error.as_ref() } {
        None => done(Ok(())),
        Some(e) if left == 0 => done(Err(e.localizedDescription().to_string())),
        Some(_) => {
            let done = done.clone();
            later(Duration::from_millis(700), move |main| try_to_forget(main, id, left - 1, done.clone()));
        }
    });
    unsafe { WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(&name, &block, main) };
}

fn uuid(id: [u8; 16]) -> Option<Retained<NSUUID>> {
    // Through text, because NSUUID::from_bytes in objc2-foundation 0.3.2 fails its own type check.
    let hex: String = id.iter().enumerate().map(|(i, b)| if [4, 6, 8, 10].contains(&i) { format!("-{b:02X}") } else { format!("{b:02X}") }).collect();
    NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(&hex))
}
