//! A request as data: method, address, headers and what is sent along. Checked here, wherever it came from, and written out as a cURL command.
use crate::{
    js,
    quote::{has_keys, quote},
};
use base::machine::{Fault, Kind};
use serde::Serialize;
use serde_json::Value;
use url::Url;

pub const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const MOST: usize = 10_000_000;

/// In JSON: `{"method":"GET","url":"...","headers":[["name","value"]],"body":""}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// The connection itself fills these in. Sent by hand, they would be wrong as soon as the payload changes.
pub fn is_filled(name: &str) -> bool {
    const NAMES: [&str; 9] = ["host", "content-length", "connection", "accept-encoding", "transfer-encoding", "keep-alive", "te", "trailer", "upgrade"];
    let one_line = |rest: &str| !rest.contains(js::ends_line);
    let proxy = name.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("proxy-")) && one_line(&name[6..]);
    proxy || name.strip_prefix(':').is_some_and(one_line) || NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// The headers a person may see and change.
pub fn kept(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers.iter().filter(|(k, _)| !k.is_empty() && !is_filled(k)).cloned().collect()
}

fn no<T>(words: impl Into<String>) -> Result<T, Fault> {
    Err(Fault::new(Kind::Other, words))
}

/// Reads `[name, value]` pairs as they come from the screens. Values may be numbers, and a text counts as a list of its characters, as in JavaScript.
fn read_headers(headers: &Value) -> Result<Vec<(String, String)>, Fault> {
    let mut all = Vec::new();
    for pair in headers.as_array().into_iter().flatten() {
        let (name, value) = match pair {
            Value::Array(pair) => (pair.first().filter(|n| js::truthy(n)).map(js::string), pair.get(1).map(js::string)),
            Value::String(text) => (text.chars().next().map(String::from), text.chars().nth(1).map(String::from)),
            _ => return no("A header needs a name and a value."),
        };
        all.push((name.unwrap_or_default(), value.unwrap_or_else(|| "undefined".into())));
    }
    Ok(kept(&all))
}

pub fn check_request(draft: &Value) -> Result<Request, Fault> {
    let given = |key: &str| draft.get(key).filter(|v| !v.is_null());
    let method = given("method").map(js::string).unwrap_or_default().to_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return no("That method is not supported.");
    }
    let Some(url) = given("url").and_then(|u| Url::parse(js::trim(&js::string(u))).ok()) else {
        return no("The address is not complete. It should start with http:// or https://.");
    };
    if !["http", "https"].contains(&url.scheme()) {
        return no("Only http and https addresses can be called.");
    }
    if !url.username().is_empty() || url.password().is_some_and(|p| !p.is_empty()) {
        return no("Put the user name and password in an Authorization header, not in the address.");
    }
    let headers = read_headers(&draft["headers"])?;
    for (name, value) in &headers {
        if !name.bytes().all(|b| js::is_word(b) || b"!#$%&'*+.^`|~-".contains(&b)) {
            return no(format!("“{}” is not a valid header name.", js::cut(name, 60)));
        }
        if value.contains(['\r', '\n', '\0']) {
            return no(format!("The header {name} may not contain a line break."));
        }
    }
    let body = given("body").filter(|_| method != "HEAD").map(js::string).unwrap_or_default();
    if js::longer(&body, MOST) {
        return no("The payload is larger than 10 MB.");
    }
    Ok(Request { method, url: url.into(), headers, body })
}

/// A line break is fine between quotes. Any other control character would act as a key when you paste, so then everything is written out in the form
/// bash and zsh read back. No quote mark or backslash is left in it, so a shell that does not know the form still runs nothing.
fn spell(text: &str) -> String {
    let bytes = text.bytes().map(|b| if matches!(b, b' '..=b'~') && b != b'\'' && b != b'\\' { char::from(b).to_string() } else { format!("\\x{b:02x}") });
    format!("$'{}'", bytes.collect::<String>())
}

fn safe(text: &str) -> String {
    if text.split('\n').any(has_keys) { spell(text) } else { quote(text) }
}

/// One command that does the same in any terminal. Everything a page could have chosen is quoted, so nothing in it can run.
pub fn to_curl(draft: &Value) -> Result<String, Fault> {
    let Request { method, url, headers, body } = check_request(draft)?;
    let mut parts = vec![format!("curl {}{}", if url.contains(['[', ']', '{', '}']) { "--globoff " } else { "" }, safe(&url))];
    if method == "HEAD" {
        parts.push("--head".into());
    } else if method != if body.is_empty() { "GET" } else { "POST" } {
        parts.push(format!("--request {method}"));
    }
    parts.extend(headers.iter().map(|(k, v)| format!("--header {}", safe(&if v.is_empty() { format!("{k};") } else { format!("{k}: {v}") }))));
    if !body.is_empty() {
        parts.push(format!("--data-raw {}", safe(&body)));
    }
    parts.push("--compressed".into());
    Ok(parts.join(" \\\n  "))
}
