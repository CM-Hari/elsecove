//! Decides what each profile may reach. Dev: granted ports on the server's localhost, plus public sites. Web: public sites only.
use crate::address::{Class, class_of, classify, is_local_name, is_loopback_host, plain, read, unbracket};
use crate::head::Headers;
use crate::web::Address;
use base::machine::{Fault, Kind, Later};
use std::{collections::HashSet, net::IpAddr, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    Dev,
    Web,
}

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Profile::Dev => "dev",
            Profile::Web => "web",
        }
    }
}

/// Looks names up on the server, never on this computer.
pub trait Resolve: Send + Sync {
    /// Every address the name has there. Empty when there is no such name.
    fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>>;
    /// The server's own addresses, or None if they could not be read. Then nothing but localhost is reached,
    /// because there is no telling which address is the server itself.
    fn own(&self) -> Option<Arc<HashSet<IpAddr>>>;
}

/// The exact address to dial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub host: String,
    pub port: u16,
    /// On the server itself, where a page needs permission to call.
    pub local: bool,
    /// Its other addresses, for when the first one does not answer.
    pub or: Vec<String>,
}

fn blocked(why: String) -> Fault {
    Fault::new(Kind::Blocked(None), why)
}

/// Names other than localhost are looked up on the server, and the checked address is what gets dialled,
/// so a name cannot change between the check and the connection. `app` is the product's name, for one message.
pub async fn decide(profile: Profile, host: &str, port: u16, allowed: impl Fn(u16) -> bool, names: &dyn Resolve, app: &str) -> Result<Place, Fault> {
    let host = unbracket(host).to_lowercase();
    let local = is_local_name(&host);
    if local || classify(&host) == Class::Loopback {
        if profile != Profile::Dev {
            return Err(blocked("the Web profile cannot reach the server's localhost".into()));
        }
        if !allowed(port) {
            return Err(Fault::new(Kind::Blocked(Some(port)), format!("port {port} on the server is not allowed yet")));
        }
        return Ok(Place { host: if local { "localhost".into() } else { host }, port, local: true, or: Vec::new() });
    }
    let Some(own) = names.own() else {
        return Err(blocked(format!("{app} could not read the server's own addresses, so only its localhost can be opened. Disconnect and connect again")));
    };
    let found = if host.parse::<IpAddr>().is_ok() {
        vec![host.clone()]
    } else if is_name(&host) {
        names.lookup(&host).await?
    } else {
        Vec::new()
    };
    let found: Vec<String> = found.iter().map(|a| plain(a)).collect();
    let Some(first) = found.first() else {
        return Err(Fault::new(Kind::Other, format!("the server cannot find {host}")));
    };
    for text in &found {
        // one bad address condemns the name
        let ip = read(text);
        let class = ip.map_or(Class::Invalid, class_of);
        if class != Class::Public {
            return Err(blocked(format!("{host} is a {} address ({text})", class.name())));
        }
        if own.iter().any(|mine| Some(mine.to_canonical()) == ip) {
            return Err(blocked(format!("{host} is the server's own address ({text})")));
        }
    }
    let best = found.iter().find(|a| matches!(read(a), Some(IpAddr::V4(_)))).unwrap_or(first);
    Ok(Place { host: best.clone(), port, local: false, or: Vec::new() })
}

/// Names go to a command on the server, so only the letters that names are made of get there.
fn is_name(host: &str) -> bool {
    !host.starts_with('-') && (1..=253).contains(&host.len()) && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// Which page is asking? The browser labels its requests with these headers, and page scripts cannot set them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub method: String,
    /// Sec-Fetch-Site, Sec-Fetch-Mode and Sec-Fetch-Dest.
    pub site: Option<String>,
    pub mode: Option<String>,
    pub dest: Option<String>,
    pub origin: Option<String>,
    pub referer: Option<String>,
}

impl Facts {
    /// A header that came twice is joined with a comma, and then fits none of the answers that open a door.
    pub fn of(method: &str, headers: &Headers) -> Facts {
        let get = |name| headers.text(name);
        Facts {
            method: method.to_owned(),
            site: get("sec-fetch-site"),
            mode: get("sec-fetch-mode"),
            dest: get("sec-fetch-dest"),
            origin: get("origin"),
            referer: get("referer"),
        }
    }
    /// The page that asks, if the headers name one.
    fn from(&self) -> Option<&str> {
        let named = |v: &'_ Option<String>| v.as_deref().is_some_and(|v| !v.is_empty());
        if named(&self.origin) && !is_nobody(&self.origin) { self.origin.as_deref() } else { self.referer.as_deref().filter(|r| !r.is_empty()) }
    }
    /// Sign-in redirects land here: a public site sending the whole tab to localhost with a plain GET.
    fn brings_back(&self) -> bool {
        let is = |v: &Option<String>, want| v.as_deref() == Some(want);
        is(&self.site, "cross-site") && self.method == "GET" && is(&self.mode, "navigate") && is(&self.dest, "document")
    }
}

fn is_nobody(origin: &Option<String>) -> bool {
    origin.as_deref() == Some("null")
}

fn is_local_page(address: &str) -> bool {
    Address::parse(address).is_some_and(|a| is_loopback_host(&a.host))
}

/// May the page these facts describe call something on the server's localhost?
pub fn page_may_call(facts: &Facts) -> bool {
    matches!(facts.site.as_deref(), Some("none" | "same-origin" | "same-site")) || facts.from().is_some_and(is_local_page) || facts.brings_back()
}

/// The same question when the engine also names the page itself. Both have to say yes.
/// `null` and nothing at all are what a page without an address of its own has, such as a sandboxed frame. They tell nothing, so the headers decide.
pub fn both_agree(facts: &Facts, page: Option<&str>) -> bool {
    if !page_may_call(facts) {
        return false;
    }
    let Some(page) = page.filter(|p| !p.is_empty() && *p != "null") else { return true };
    let Some(page) = Address::parse(page) else { return false };
    let same = match facts.origin.as_deref() {
        None | Some("" | "null") => true,
        Some(said) => Address::parse(said).is_some_and(|said| said.same_origin(&page)),
    };
    same && (is_loopback_host(&page.host) || facts.brings_back())
}
