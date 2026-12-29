//! Fetches something for the app itself: no cookies, nothing kept, and no page involved.
use super::on_main;
use crate::Fetched;
use gtk::{gio, glib};
use soup::prelude::*;
use std::time::Duration;

/// `through`: the port of a proxy on this computer.
pub fn fetch(address: &str, through: Option<u16>, patience: Duration, done: impl FnOnce(Option<Fetched>) + Send + 'static) {
    let address = address.to_string();
    on_main(move |_| {
        let session = soup::Session::new();
        session.set_timeout(u32::try_from(patience.as_secs().max(1)).unwrap_or(60));
        if let Some(port) = through {
            session.set_proxy_resolver(Some(&gio::SimpleProxyResolver::new(Some(&format!("http://127.0.0.1:{port}")), [""; 0])));
        }
        let Ok(message) = soup::Message::new("GET", &address) else { return done(None) };
        let (kept, stop) = (session.clone(), gio::Cancellable::new());
        let late = stop.clone();
        glib::timeout_add_local_once(patience, move || late.cancel());
        let asked = message.clone();
        session.send_and_read_async(&message, glib::Priority::DEFAULT, Some(&stop), move |answer| {
            let _ = &kept;
            done(answer.ok().map(|body| Fetched {
                status: u16::try_from(asked.status_code()).unwrap_or(0),
                kind: asked.response_headers().and_then(|h| h.one("Content-Type")).map(|s| s.to_string()).unwrap_or_default(),
                body: body.to_vec(),
            }));
        });
    });
}
