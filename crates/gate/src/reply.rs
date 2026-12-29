//! What is asked, what comes back, and the pages that say why something did not open.
use crate::{body::Body, head::Headers, wires::Wired};
use base::machine::{Fault, Kind};

/// One request for a web address, whoever makes it.
pub struct Request {
    pub method: String,
    /// The whole address, such as `http://localhost:3000/a?b`.
    pub url: String,
    pub headers: Headers,
    pub body: Body,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self { method: "GET".into(), url: url.into(), headers: Headers::default(), body: Body::empty() }
    }
}

pub struct Reply {
    pub status: u16,
    pub reason: String,
    pub headers: Headers,
    pub body: Body,
    /// The open WebSocket, when the status is 101.
    pub socket: Option<Wired>,
}

impl Reply {
    pub fn new(status: u16, body: Body) -> Self {
        Self { status, reason: reason(status).to_owned(), headers: Headers::default(), body, socket: None }
    }
}

pub fn reason(status: u16) -> &'static str {
    match status {
        101 => "Switching Protocols",
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        408 => "Request Timeout",
        431 => "Request Header Fields Too Large",
        502 => "Bad Gateway",
        _ => "",
    }
}

fn escape(text: &str) -> String {
    text.chars().map(|c| if "&<>\"".contains(c) { format!("&#{};", u32::from(c)) } else { c.to_string() }).collect()
}

/// `page`: a person is going to read this in a tab. Everything else gets one line of text.
pub fn failed(why: &Fault, page: bool) -> Reply {
    let blocked = matches!(why.kind, Kind::Blocked(_));
    let (title, text, waits) = match why.kind {
        Kind::Blocked(_) => ("Blocked", why.words.clone(), false),
        Kind::Down => ("Reconnecting to the server", "The SSH connection dropped. This page reloads as soon as it is back.".into(), true),
        Kind::Open(NOBODY) => ("Nothing is running there yet", format!("{} This page opens by itself once it does.", why.words), true),
        _ => ("This page could not open", why.words.clone(), false),
    };
    let body = if page { error_page(title, &text, waits) } else { format!("{title}: {text}\n") };
    let mut reply = Reply::new(if blocked { 403 } else { 502 }, Body::whole(body));
    reply.headers.push("content-type", if page { "text/html; charset=utf-8" } else { "text/plain; charset=utf-8" });
    reply.headers.push("cache-control", "no-store");
    reply.headers.push("x-ssh-browser", if blocked { "blocked" } else { "failed" });
    reply
}

/// SSH's own number for a port that nothing listens on. Only the server's localhost keeps it, because only there can a person start the app.
pub const NOBODY: u32 = 2;

fn error_page(title: &str, text: &str, waits: bool) -> String {
    let (title, text, again) = (escape(title), escape(text), if waits { "<meta http-equiv=\"refresh\" content=\"2\">" } else { "" });
    format!(
        "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title>{again}
<style>:root{{color-scheme:light dark}}body{{font:15px/1.55 system-ui,sans-serif;margin:22vh auto 0;max-width:30rem;padding:0 24px;overflow-wrap:anywhere}}h1{{font-size:20px;line-height:28px;font-weight:500;margin:0 0 8px}}p{{margin:0;opacity:.75}}</style>
<h1>{title}</h1><p>{text}</p>"
    )
}
