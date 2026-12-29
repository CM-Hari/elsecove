//! Every connection that a machine has open.
use crate::{
    js::{self, pattern},
    shared,
};
use base::machine::{Fault, Machine};
use regex::{Captures, Regex};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

/// What usually answers on a port.
pub const SERVICES: [(u16, &str); 27] = [
    (22, "SSH"),
    (25, "mail"),
    (53, "DNS"),
    (80, "web"),
    (123, "time"),
    (443, "secure web"),
    (465, "mail"),
    (587, "mail"),
    (631, "printing"),
    (853, "DNS"),
    (993, "mail"),
    (1433, "SQL Server"),
    (2375, "Docker"),
    (2376, "Docker"),
    (3306, "MySQL"),
    (4317, "telemetry"),
    (5222, "messaging"),
    (5223, "Apple push"),
    (5432, "PostgreSQL"),
    (5672, "RabbitMQ"),
    (6379, "Redis"),
    (6443, "Kubernetes"),
    (8883, "MQTT"),
    (9092, "Kafka"),
    (9200, "Elasticsearch"),
    (11211, "Memcached"),
    (27017, "MongoDB"),
];

// Command lines are not read, because they can contain passwords. Names are not looked up, because that would tell a DNS server what you are looking at.
const SCRIPT: &str = "if command -v ss >/dev/null 2>&1; then echo ss; ss -tnapH; else echo lsof; lsof -nP -iTCP -sTCP:LISTEN,ESTABLISHED,SYN_SENT -FpcnT 2>/dev/null; fi; echo ==";

/// A port that something listens on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Port {
    /// As the machine wrote it. A machine that makes things up can give a number that is no port.
    #[serde(serialize_with = "js::write")]
    pub port: f64,
    pub name: String,
    /// Other machines can reach it.
    pub open: bool,
    pub service: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    In,
    Out,
}

/// Connections that are alike, and how many there are.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Live {
    pub way: Way,
    #[serde(serialize_with = "js::write")]
    pub port: f64,
    /// The other machine, or nothing when it is the same one.
    pub peer: String,
    pub name: String,
    /// There is no answer yet.
    pub waiting: bool,
    pub count: usize,
    pub service: &'static str,
}

/// As JSON it is what the screens read as `net().machine`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Connections {
    pub ports: Vec<Port>,
    pub live: Vec<Live>,
}

struct Patterns {
    end: Regex,
    name: Regex,
    code: Regex,
}

static IS: LazyLock<Patterns> =
    LazyLock::new(|| Patterns { end: pattern(r"^(.*):(\d+|\*)$"), name: pattern(r#"\(\("([^"]+)""#), code: pattern(r"\\x([0-9a-f]{2})") });

fn service(port: f64) -> &'static str {
    js::port(port).and_then(|p| SERVICES.iter().find(|(n, _)| *n == p)).map_or("", |(_, name)| name)
}

/// One end of a connection.
struct End<'a> {
    host: &'a str,
    port: f64,
}

fn end(text: &str) -> Option<End<'_>> {
    let (_, [host, port]) = IS.end.captures(text)?.extract();
    let host = host.strip_prefix('[').unwrap_or(host);
    let host = host.strip_suffix(']').unwrap_or(host).split('%').next().unwrap_or_default();
    Some(End { host: host.strip_prefix("::ffff:").unwrap_or(host), port: js::or_zero(js::number(port)) })
}

fn near(host: &str) -> bool {
    host.starts_with("127.") || host == "::1" || host == "localhost"
}

#[derive(PartialEq, Clone, Copy)]
enum State {
    Listen,
    Open,
    Asking,
}

struct Line<'a> {
    state: State,
    here: End<'a>,
    there: Option<End<'a>>,
    name: String,
}

fn line<'a>(state: State, here: &'a str, there: Option<&'a str>, name: &str) -> Option<Line<'a>> {
    let here = end(here).filter(|e| js::truthy(e.port))?;
    Some(Line { state, here, there: there.and_then(end), name: name.into() })
}

fn read_ss<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Line<'a>> {
    let read = |l: &'a str| {
        let w = js::words(l);
        let state = match w[0] {
            "LISTEN" => State::Listen,
            "ESTAB" => State::Open,
            "SYN-SENT" => State::Asking,
            _ => return None,
        };
        let name = IS.name.captures(l).and_then(|c| c.get(1)).map_or("", |m| m.as_str());
        line(state, w.get(3)?, w.get(4).copied().filter(|_| state != State::Listen), name)
    };
    lines.filter_map(read).collect()
}

fn read_lsof<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Line<'a>> {
    let (mut name, mut at, mut rows) = (String::new(), "", Vec::new());
    let letter = |c: &Captures| u8::from_str_radix(&c[1], 16).map_or(String::new(), |b| char::from(b).to_string());
    for l in lines {
        if let Some(n) = l.strip_prefix('c') {
            name = IS.code.replace_all(n, letter).into_owned();
        } else if let Some(a) = l.strip_prefix('n') {
            at = a;
        } else if let Some(state) = l.strip_prefix("TST=").filter(|_| !at.is_empty()) {
            let mut ends = at.split("->");
            let state = match state {
                "LISTEN" => State::Listen,
                "SYN_SENT" => State::Asking,
                _ => State::Open,
            };
            rows.extend(line(state, ends.next().unwrap_or_default(), ends.next(), &name));
            at = "";
        }
    }
    rows
}

pub fn parse_connections(out: &str) -> Connections {
    let mut lines = out.split('\n');
    let rows = if js::trim(lines.next().unwrap_or_default()) == "ss" { read_ss(lines) } else { read_lsof(lines) };
    // Every port here is above zero, and such numbers sort the same way as their bits.
    let mut ports = BTreeMap::<u64, Port>::new();
    for l in rows.iter().filter(|l| l.state == State::Listen) {
        let port = l.here.port;
        let p = ports.entry(port.to_bits()).or_insert_with(|| Port { port, name: String::new(), open: false, service: service(port) });
        if p.name.is_empty() {
            p.name.clone_from(&l.name);
        }
        p.open |= !near(l.here.host);
    }
    let (mut live, mut known) = (Vec::<Live>::new(), HashMap::new());
    for l in rows.iter().filter(|l| l.state != State::Listen) {
        let Some(there) = &l.there else { continue };
        let (inward, same) = (ports.get(&l.here.port.to_bits()), near(there.host) || there.host == l.here.host);
        if inward.is_none() && same && ports.contains_key(&there.port.to_bits()) {
            continue; // the other end of a connection already listed as coming in
        }
        let (way, port) = if inward.is_some() { (Way::In, l.here.port) } else { (Way::Out, there.port) };
        let peer = if same { "" } else { there.host };
        let name = if l.name.is_empty() { inward.map_or("", |p| &p.name) } else { &l.name };
        let waiting = l.state == State::Asking;
        let at = *known.entry((way, port.to_bits(), peer, name, waiting)).or_insert(live.len());
        match live.get_mut(at) {
            Some(old) => old.count += 1,
            None => live.push(Live { way, port, peer: peer.into(), name: name.into(), waiting, count: 1, service: service(port) }),
        }
    }
    live.sort_by(|a, b| a.way.cmp(&b.way).then(b.count.cmp(&a.count)).then(a.port.total_cmp(&b.port)));
    Connections { ports: ports.into_values().collect(), live }
}

/// Asks a machine for its connections.
pub async fn connections(machine: &dyn Machine) -> Result<Connections, Fault> {
    let said = shared::ask(machine, &shared::plain_sh(SCRIPT)).await;
    if !said.out.contains("==") {
        return Err(Fault::new(said.kind, "The list of connections could not be read."));
    }
    Ok(parse_connections(&said.out))
}
