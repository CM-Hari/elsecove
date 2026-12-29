//! Turns what a person types into an address.
pub use crate::search::{ENGINES, Engine, encode, engine};

use crate::{
    js::{self, is_space, pattern},
    redact::redact,
};
use regex::Regex;
use std::{
    net::{IpAddr, Ipv6Addr},
    sync::LazyLock,
};
use url::Url;

/// "node.js" and "package.json" look like site names but no site can end that way, so they are searches.
const FILES: [&str; 24] = [
    "js", "jsx", "ts", "tsx", "mjs", "cjs", "json", "css", "htm", "html", "yml", "yaml", "toml", "txt", "lock", "env", "vue", "svelte", "java", "cpp", "exe",
    "dll", "log", "sql",
];

/// The host in front of a port, a path or the end.
static HOST: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\[[0-9A-Fa-f:]+\]|[^/:?#]+)(?::[0-9]{1,5})?(?:[/?#]|$)"));
static SITE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[A-Za-z0-9-]+\.)+[A-Za-z0-9-]{2,}$"));
/// file:, javascript: and friends. `shop:3000` is a name with a port.
static SCHEME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z][A-Za-z0-9+.-]*:"));
static PORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_.-]+:[0-9]"));

/// localhost under any of its names, with or without the brackets of an IPv6 address.
pub fn is_loopback(host: &str) -> bool {
    let mut labels = host.strip_suffix('.').unwrap_or(host).rsplit('.');
    if labels.next().is_some_and(|last| last.eq_ignore_ascii_case("localhost")) && labels.all(|l| !l.is_empty()) {
        return true;
    }
    let ip = host.strip_prefix('[').unwrap_or(host);
    let ip = ip.strip_suffix(']').unwrap_or(ip);
    let ip = ip.split('%').next().unwrap_or(ip); // the network card some systems name after an address
    match ip.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        Ok(IpAddr::V4(ip)) => ip.is_loopback(),
        Ok(IpAddr::V6(ip)) => ip == Ipv6Addr::LOCALHOST,
        Err(_) => false,
    }
}

fn starts_with_web(text: &str, mark: &str) -> bool {
    ["http", "https"].iter().any(|s| text.get(..s.len()).is_some_and(|t| t.eq_ignore_ascii_case(s)) && text[s.len()..].starts_with(mark))
}

/// The address to open for what was typed: an address, a port, or a search. Nothing if that kind of address cannot be opened, or is wrong.
pub fn to_url(text: &str, engine_id: &str) -> Option<String> {
    let read = |text: &str| Url::parse(text).ok().map(String::from);
    let t = js::trim(text);
    if t.is_empty() {
        return None;
    }
    let digits = t.strip_prefix(':').unwrap_or(t);
    if (1..=5).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        return Some(format!("http://localhost:{digits}/"));
    }
    if starts_with_web(t, "://") {
        return read(t);
    }
    if !t.contains(is_space) {
        if let Some(host) = HOST.captures(t).and_then(|c| c.get(1)).map(|m| m.as_str()) {
            if is_loopback(host) {
                return read(&format!("http://{t}"));
            }
            let file = host == t && host.rsplit('.').next().is_some_and(|end| FILES.iter().any(|f| f.eq_ignore_ascii_case(end)));
            if SITE.is_match(host) && !file {
                let scheme = if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') { "http" } else { "https" };
                if let Some(url) = read(&format!("{scheme}://{t}")) {
                    return Some(url);
                }
            }
        }
        if SCHEME.is_match(t) && !PORT.is_match(t) {
            return None;
        }
    }
    Some(format!("{}{}", engine(engine_id).url, encode(t)))
}

/// True when typing this would search the web instead of opening an address.
pub fn is_search(text: &str) -> bool {
    !starts_with_web(js::trim(text), ":") && to_url(text, ENGINES[0].id).is_some_and(|u| u.starts_with(ENGINES[0].url))
}

/// Logins, server names with a port, IP addresses and paths.
static PRIVATE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"@|://|:[0-9]|^[/~\\]|^[A-Za-z]:\\|[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+|\.(?i-u:internal|local|lan|corp|home|intranet)$"));

/// Anything that looks like a key: long, or not so long but with letters and digits mixed.
fn like_a_key(word: &str) -> bool {
    let mixed = word.bytes().any(|b| b.is_ascii_digit()) && word.bytes().any(|b| b.is_ascii_alphabetic());
    js::longer(word, 31) || (mixed && js::longer(word, 15))
}

/// Suggestions are asked for while you type, before you press Return. So only what reads like a search may leave: no logins, server names with a
/// port, IP addresses, paths, or anything that looks like a key.
pub fn may_suggest(text: &str) -> bool {
    is_search(text) && redact(text) == text && !js::trim(text).split(is_space).any(|w| PRIVATE.is_match(w) || like_a_key(w))
}

pub fn is_local(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.host_str().is_some_and(is_loopback))
}

pub fn port_of(url: &str) -> Option<u16> {
    let u = Url::parse(url).ok()?;
    Some(u.port().unwrap_or(if u.scheme() == "https" { 443 } else { 80 }))
}

/// Host and port, without `www.` What is no address stays as it is.
pub fn site(url: &str) -> String {
    let Ok(u) = Url::parse(url) else { return url.to_owned() };
    let host = u.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    u.port().map_or_else(|| host.to_owned(), |p| format!("{host}:{p}"))
}

/// What the address bar shows: short, but always true to where you are. A name and password in front of the host could pose as one, so they are left out.
pub fn pretty(url: &str) -> String {
    let mut out = url.to_owned();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let rest = rest[..end].rfind('@').map_or(rest, |at| &rest[at + 1..]);
            let near = ["localhost", "127.", "[::1]"].iter().any(|h| rest.starts_with(h));
            out = if scheme == "https://" || near { rest.to_owned() } else { format!("{scheme}{rest}") };
            break;
        }
    }
    if out.len() > 1 && out.find('/') == Some(out.len() - 1) {
        out.pop();
    }
    out
}
