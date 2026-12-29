//! Reads a web address the way browsers do, so that the host that is checked is the host that is meant.
use crate::address::{old_spelling, spell};
use std::net::Ipv6Addr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub scheme: String,
    /// Lower case, with brackets around an IPv6 address. Empty for addresses without one, such as `data:`.
    pub host: String,
    /// Only when it differs from the usual one of the scheme.
    pub port: Option<u16>,
    /// The path and what follows the question mark, as it is sent to a web server. For other schemes it is only roughly right, and not used.
    pub path: String,
}

impl Address {
    pub fn port_or_usual(&self) -> u16 {
        self.port.or_else(|| usual_port(&self.scheme)).unwrap_or(0)
    }
    /// The host with its port, as a Host header has it.
    pub fn place(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }
    pub fn same_origin(&self, other: &Address) -> bool {
        !self.host.is_empty() && self.scheme == other.scheme && self.host == other.host && self.port_or_usual() == other.port_or_usual()
    }

    pub fn parse(text: &str) -> Option<Address> {
        let text: String = text.trim_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        let (scheme, rest) = text.split_once(':')?;
        if !scheme.starts_with(|c: char| c.is_ascii_alphabetic()) || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)) {
            return None;
        }
        let scheme = scheme.to_ascii_lowercase();
        let known = usual_port(&scheme).is_some();
        let rest = rest.split('#').next().unwrap_or("");
        let slash = |c: char| c == '/' || (known && c == '\\');
        let rest = if known {
            rest.trim_start_matches(slash)
        } else {
            match rest.strip_prefix("//") {
                Some(rest) if scheme != "file" => rest,
                _ => return Some(Address { scheme, host: String::new(), port: None, path: rest.to_owned() }),
            }
        };
        let end = rest.find(|c| slash(c) || c == '?').unwrap_or(rest.len());
        let (authority, rest) = rest.split_at(end);
        let named = authority.rsplit_once('@').map_or(authority, |(_, h)| h); // a login in front of the host is not sent on
        let colon = named.rfind(':').filter(|&i| !named[i..].contains(']'));
        let (host, port) = colon.map_or((named, ""), |i| (&named[..i], &named[i + 1..]));
        let host = read_host(host, known)?;
        if host.is_empty() && (known || colon.is_some() || named.len() < authority.len()) {
            return None;
        }
        let port = match port {
            "" => None,
            p if p.bytes().all(|b| b.is_ascii_digit()) => Some(p.trim_start_matches('0')).map(|p| if p.is_empty() { "0" } else { p }).map(str::parse::<u16>),
            _ => return None,
        };
        let port = port.transpose().ok()?.filter(|&p| Some(p) != usual_port(&scheme));
        Some(Address { scheme, host, port, path: read_path(rest, known) })
    }
}

fn usual_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        _ => None,
    }
}

fn read_host(host: &str, known: bool) -> Option<String> {
    if let Some(inner) = host.strip_prefix('[') {
        return inner.strip_suffix(']')?.parse::<Ipv6Addr>().ok().map(|a| format!("[{}]", spell(a)));
    }
    let never = |c: char| c <= ' ' || "#/:<>?@[\\]^|".contains(c);
    if !known {
        return (host.is_ascii() && !host.contains(never)).then(|| escape(host, ""));
    }
    // A name with other letters in it always arrives in its ASCII form (xn--…). One that does not is refused instead of guessed at.
    let host = String::from_utf8(unescape(host)).ok().filter(|h| h.is_ascii())?.to_ascii_lowercase();
    if host.contains(never) || host.contains(['%', '\x7f']) {
        return None;
    }
    match old_spelling(&host) {
        Some(ip) => ip.map(|ip| ip.to_string()),
        None => Some(host),
    }
}

fn unescape(text: &str) -> Vec<u8> {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::with_capacity(text.len()), 0);
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|&b| char::from(b).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

fn escape(text: &str, special: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b <= b' ' || b >= 0x7f || special.as_bytes().contains(&b) { out.push_str(&format!("%{b:02X}")) } else { out.push(char::from(b)) }
    }
    out
}

/// Works out `.` and `..`, and escapes what may not be sent as it is.
fn read_path(rest: &str, known: bool) -> String {
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.strip_prefix(|c| c == '/' || (known && c == '\\')).unwrap_or(path);
    let parts: Vec<&str> = path.split(|c| c == '/' || (known && c == '\\')).collect();
    let mut out: Vec<String> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let (last, dots) = (i + 1 == parts.len(), part.to_ascii_lowercase().replace("%2e", "."));
        match dots.as_str() {
            ".." => {
                out.pop();
                if last {
                    out.push(String::new());
                }
            }
            "." if last => out.push(String::new()),
            "." => {}
            _ => out.push(escape(part, "\"#<>?^`{}")),
        }
    }
    let query = if query.is_empty() { String::new() } else { format!("?{}", escape(query, if known { "\"#<>'" } else { "\"#<>" })) };
    format!("/{}{query}", out.join("/"))
}
