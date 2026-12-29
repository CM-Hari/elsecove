//! How an address from somewhere else is put into words. The host is what says whose page it is, so it is never what gets cut off, and nothing
//! in front of it can pose as it.
use crate::js;
use regex::{Captures, Regex};
use std::sync::LazyLock;
use url::{Position, Url};

/// How much of a host and of a whole address is usually shown.
pub const HOST: usize = 60;
pub const ADDRESS: usize = 240;

static UNSEEN: LazyLock<Regex> = LazyLock::new(|| js::pattern(r"[UNSEEN\p{Zl}\p{Zp}]"));

fn number(n: u32) -> String {
    format!("⟨{n:x}⟩")
}

/// Shows characters nobody can see as their number.
pub fn visible(text: &str) -> String {
    UNSEEN.replace_all(text, |c: &Captures| c[0].chars().map(|c| number(c.into())).collect::<String>()).into_owned()
}

/// The first `most` characters. If the cut went through one, its first half is shown as a number too.
fn beginning(text: &str, most: usize) -> String {
    let part = char::decode_utf16(text.encode_utf16().take(most));
    visible(&part.map(|c| c.map_or_else(|half| number(half.unpaired_surrogate().into()), String::from)).collect::<String>())
}

/// The end of a long host name says whose it is, so the start is what goes.
pub fn short(host: &str, most: usize) -> String {
    if !js::longer(host, most) {
        return host.to_owned();
    }
    let long = js::length(host);
    // With 1 the original asks for the last 0 characters, which in JavaScript are all of them, and with 0 for all but the first.
    let from = if most > 1 { long + 1 - most } else { 1 - most };
    let units: Vec<u16> = host.encode_utf16().skip(from).collect();
    format!("…{}", String::from_utf16_lossy(&units))
}

/// The whole address, up to `most` characters. A name and password in front of the host are left out, because they can be made to look like one.
pub fn tell(url: &str, most: usize) -> String {
    let Some(u) = Url::parse(url).ok().filter(|u| u.host_str().is_some_and(|h| !h.is_empty())) else { return beginning(url, most) };
    let part = |mark: &str, text: Option<&str>| text.filter(|t| !t.is_empty()).map(|t| format!("{mark}{t}")).unwrap_or_default();
    let rest = format!("{}{}{}", u.path(), part("?", u.query()), part("#", u.fragment()));
    let head = format!("{}://{}", u.scheme(), short(&u[Position::BeforeHost..Position::AfterPort], 120));
    let room = most.saturating_sub(js::length(&head)).max(12);
    let rest = if rest == "/" {
        String::new()
    } else if js::longer(&rest, room) {
        format!("{}…", js::cut(&rest, room - 1))
    } else {
        rest
    };
    visible(&(head + &rest))
}
