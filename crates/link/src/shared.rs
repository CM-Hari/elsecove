//! Short copies of two things that other parts have as well, kept together here so that they can be merged.
use std::net::Ipv6Addr;

/// An IPv4 address written as an IPv6 one, back in its usual form. Anything else stays as it is.
pub fn plain(ip: &str) -> String {
    let ip = ip.split('%').next().unwrap_or_default(); // the network card some systems name after a link-local address
    match ip.parse::<Ipv6Addr>().ok().and_then(|a| a.to_ipv4_mapped()) {
        Some(four) => four.to_string(),
        None => ip.into(),
    }
}

/// Puts text into a shell command so that it stays text, in any login shell. A quote mark and a backslash go between double quotes.
/// The usual '\'' is not enough: the fish shell reads \' inside single quotes as a quote mark, and the rest of the text would run.
pub fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out.push_str(r#"'"'"'"#),
            '\\' => out.push_str(r#"'"\\"'"#),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}
