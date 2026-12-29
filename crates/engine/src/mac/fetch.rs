//! Fetches something for the app itself: no cookies, nothing kept, and no page involved.
use crate::common::Fetched;
use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSNumber, NSString, NSURL, NSURLRequestCachePolicy, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration,
};
use std::{sync::Mutex, time::Duration};

/// `through`: the port of a proxy on this Mac. `done` is called on another thread.
pub fn fetch(address: &str, through: Option<u16>, patience: Duration, done: impl FnOnce(Option<Fetched>) + Send + 'static) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else { return done(None) };
    let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    config.setHTTPShouldSetCookies(false);
    config.setHTTPCookieStorage(None);
    config.setURLCredentialStorage(None);
    config.setURLCache(None);
    config.setTimeoutIntervalForResource(patience.as_secs_f64());
    if let Some(port) = through {
        let (host, port, yes) = (NSString::from_str("127.0.0.1"), NSNumber::new_i32(port.into()), NSNumber::new_i32(1));
        let entries: [(&str, &AnyObject); 6] =
            [("HTTPEnable", &yes), ("HTTPProxy", &host), ("HTTPPort", &port), ("HTTPSEnable", &yes), ("HTTPSProxy", &host), ("HTTPSPort", &port)];
        let keys = entries.map(|e| NSString::from_str(e.0));
        let dictionary: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(&keys.each_ref().map(|k| &**k), &entries.map(|e| e.1));
        unsafe { config.setConnectionProxyDictionary(Some(dictionary.cast_unchecked())) };
    }
    let session = NSURLSession::sessionWithConfiguration(&config);
    let request = NSMutableURLRequest::requestWithURL(&url);
    request.setCachePolicy(NSURLRequestCachePolicy::ReloadIgnoringLocalCacheData);
    let done = Mutex::new(Some(done));
    let block = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, _: *mut NSError| {
        let answer = unsafe { response.as_ref() }.and_then(|r| r.downcast_ref::<NSHTTPURLResponse>()).map(|r| Fetched {
            status: u16::try_from(r.statusCode()).unwrap_or(0),
            kind: r.valueForHTTPHeaderField(&NSString::from_str("Content-Type")).map(|s| s.to_string()).unwrap_or_default(),
            body: unsafe { data.as_ref() }.map(NSData::to_vec).unwrap_or_default(),
        });
        if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
            done(answer);
        }
    });
    unsafe { session.dataTaskWithRequest_completionHandler(&request, &block) }.resume();
    session.finishTasksAndInvalidate();
}
