//! What is listening on the machine, asked with ordinary commands. Command lines are not read, because they can contain passwords.
use crate::{
    js::{self, pattern},
    shared,
};
use base::machine::{Fault, Machine};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashMap, sync::LazyLock};

// This runs every few seconds, so it starts as few programs as it can: one `ls` tells the folder of every process at once, and one `ps` its memory and its age.
const LINUX: &str = r#"l=$(ss -tlnpH); printf "%s\n" "$l"; echo ==; set --; for p in $(printf "%s" "$l" | grep -o "pid=[0-9]*" | cut -d= -f2 | sort -u); do read -r n 2>/dev/null < /proc/$p/comm && printf "%s\t%s\n" "$p" "$n"; set -- "$@" /proc/$p/cwd; done; [ $# -gt 0 ] && ls -ld -- "$@" 2>/dev/null; p=$(printf "%s" "$l" | grep -o "pid=[0-9]*" | cut -d= -f2 | sort -u | paste -sd, -)"#;
const OTHER: &str = r#"l=$(lsof -nP -iTCP -sTCP:LISTEN -Fpcn 2>/dev/null); printf "%s\n" "$l"; echo ==; p=$(printf "%s\n" "$l" | sed -n "s/^p//p" | sort -u | paste -sd, -); [ -n "$p" ] && lsof -a -p "$p" -d cwd -Fpn 2>/dev/null"#;

fn script() -> String {
    format!(
        r#"if command -v ss >/dev/null 2>&1; then echo ss; {LINUX}; else echo lsof; {OTHER}; fi; [ -n "$p" ] && ps -o pid=,rss=,etime= -p "$p" 2>/dev/null; echo "home $HOME""#
    )
}

/// Ports of services that a browser has no use for.
const NOT_WEB: [u16; 31] = [
    21, 22, 23, 25, 53, 110, 111, 143, 389, 445, 465, 587, 631, 636, 993, 995, 1433, 1521, 2049, 2181, 3306, 5432, 5433, 5672, 6379, 6432, 9042, 9092, 11211,
    27017, 27018,
];

struct Patterns {
    link: Regex,
    name: Regex,
    run: Regex,
    pid: Regex,
    port: Regex,
    wrapping: Regex,
    nearby: Regex,
    ss_pid: Regex,
    ss_name: Regex,
    runtime: Regex,
    general: Regex,
}

static IS: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    link: pattern(r"/proc/(\d+)/cwd -> (.*)$"),
    name: pattern(r"^(\d+)\t(.*)$"),
    run: pattern(r"^\s*(\d+) +(\d+) +(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+)\s*$"),
    pid: pattern(r"^p\d+$"),
    port: pattern(r":(\d+)$"),
    wrapping: pattern(r"^\[|\]$|%.*$"),
    nearby: pattern(r"^(127\.|0\.0\.0\.0$|\*$|::1?$|::ffff:127\.)"),
    ss_pid: pattern(r"pid=(\d+)"),
    ss_name: pattern(r#"\(\("([^"]+)""#),
    // Both are compared with small letters only.
    runtime: pattern(
        r"^(node|bun|deno|python[\d.]*|uvicorn|gunicorn|hypercorn|ruby|puma|php[\d.-]*(fpm)?|java|dotnet|beam\.smp|next-server.*|vite|esbuild|webpack|caddy|hugo|go|air|cargo|npm.*|mainthread|nginx|http-server|jupyter.*|streamlit)$",
    ),
    general: pattern(r"^(\.?venv|src|app|web|api|server|client|frontend|backend|dist|build|current|bin|www|public)$"),
});

/// Something that listens on a port. As JSON it is what the screens read as `here.apps[]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    /// As the machine wrote it, so a machine that makes things up can give a number that is no port. See `port()`.
    #[serde(serialize_with = "js::write")]
    pub port: f64,
    pub pid: Option<String>,
    /// The program, or nothing when it belongs to another account.
    pub name: String,
    /// The project it runs in, as short as it can be said.
    pub folder: String,
    pub path: String,
    /// In bytes.
    #[serde(serialize_with = "js::write_some")]
    pub memory: Option<f64>,
    /// When it was started, in milliseconds since 1970.
    #[serde(serialize_with = "js::write_some")]
    pub since: Option<f64>,
    /// A web app someone is working on, rather than a service.
    pub likely: bool,
}

impl App {
    /// The port, if the number can be one.
    pub fn port(&self) -> Option<u16> {
        js::port(self.port)
    }
}

/// "venv" or "src" says little on its own, so add the folder above it.
fn folder_name(cwd: &str, home: &str) -> String {
    if cwd.is_empty() || cwd == home {
        return String::new(); // started from the home folder: the program's name says more
    }
    let mut parts = cwd.rsplit('/').filter(|p| !p.is_empty());
    match (parts.next(), parts.next()) {
        (Some(last), Some(above)) if IS.general.is_match(&last.to_ascii_lowercase()) => format!("{above}/{last}"),
        (Some(last), _) => last.into(),
        _ => String::new(), // a system service started from "/" goes by its program name
    }
}

#[derive(Default)]
struct Process<'a> {
    name: &'a str,
    cwd: &'a str,
    memory: Option<f64>,
    since: Option<f64>,
}

/// What is known about the processes, by their number as it was written.
fn processes<'a>(lines: &[&'a str], now: f64) -> HashMap<&'a str, Process<'a>> {
    let (mut all, mut who) = (HashMap::<&str, Process>::new(), "");
    for l in lines.iter().filter(|l| !l.is_empty()) {
        if let Some(run) = IS.run.captures(l) {
            let n = |i| run.get(i).map_or(0.0, |m| js::number(m.as_str()));
            let p = all.entry(run.get(1).map_or("", |m| m.as_str())).or_default();
            p.memory = Some(n(2) * 1024.0);
            p.since = Some(now - ((n(3) * 24.0 + n(4)) * 3600.0 + n(5) * 60.0 + n(6)) * 1000.0);
        } else if let Some((_, [pid, cwd])) = IS.link.captures(l).map(|c| c.extract()) {
            all.entry(pid).or_default().cwd = js::trim(cwd);
        } else if let Some((_, [pid, name])) = IS.name.captures(l).map(|c| c.extract()) {
            all.entry(pid).or_default().name = name;
        } else if IS.pid.is_match(l) {
            who = &l[1..];
        } else if let Some(cwd) = l.strip_prefix('n').filter(|_| !who.is_empty()) {
            all.entry(who).or_default().cwd = js::trim(cwd);
        }
    }
    all
}

/// Reads the answer to the script. `now` is the time in milliseconds since 1970.
pub fn parse_apps(out: &str, now: f64) -> Vec<App> {
    let mut lines = out.split('\n');
    let kind = js::trim(lines.next().unwrap_or_default());
    let lines: Vec<&str> = lines.collect();
    let cut = lines.iter().position(|l| *l == "==");
    // Without the line between the two parts, the original takes every line but the last for the first part and all of them for the second.
    let (listening, about) = cut.map_or((&lines[..lines.len().saturating_sub(1)], &lines[..]), |i| (&lines[..i], &lines[i + 1..]));
    let home = lines.iter().find_map(|l| l.strip_prefix("home ")).map(js::trim).unwrap_or_default();
    let known = processes(about, now);
    let mut found = HashMap::<u64, App>::new();
    let mut add = |address: &str, pid: Option<&str>, name: Option<&str>| {
        let port = IS.port.captures(address).map_or(f64::NAN, |c| js::number(&c[1]));
        if !js::truthy(port) {
            return;
        }
        // The original counts back from the end by the length of the number. Zeros in front of it stay, and so does its colon.
        let host = &address[..address.len() - js::number_text(port).len() - 1];
        if !IS.nearby.is_match(&IS.wrapping.replace_all(host, "")) {
            return; // not reachable as localhost
        }
        let named = pid.is_some_and(|p| !p.is_empty());
        if found.get(&port.to_bits()).is_some_and(|old| !named || old.pid.as_ref().is_some_and(|p| !p.is_empty())) {
            return;
        }
        let p = pid.and_then(|p| known.get(p));
        let name = p.map(|p| p.name).filter(|n| !n.is_empty()).or(name).unwrap_or_default();
        let cwd = p.map_or("", |p| p.cwd);
        let in_home = !home.is_empty() && cwd.strip_prefix(home).is_some_and(|rest| rest.starts_with('/') && !rest.starts_with("/."));
        let service = js::port(port).is_some_and(|p| NOT_WEB.contains(&p));
        let app = App {
            port,
            pid: pid.map(Into::into),
            name: name.into(),
            folder: folder_name(cwd, home),
            path: p.map_or(String::new(), |p| p.cwd.replacen(home, "~", 1)), // without a home folder a "~" goes in front, as in the original
            memory: p.and_then(|p| p.memory),
            since: p.and_then(|p| p.since),
            likely: named && !service && IS.runtime.is_match(&name.to_ascii_lowercase()) && (in_home || port < 32768.0),
        };
        found.insert(port.to_bits(), app);
    };
    if kind == "ss" {
        for l in listening {
            let w = js::words(l);
            // The original gives up on the whole list when a line ends before the address.
            if let ("LISTEN", Some(address)) = (w[0], w.get(3)) {
                let part = |r: &Regex| r.captures(l).and_then(|c| c.get(1)).map(|m| m.as_str());
                add(address, part(&IS.ss_pid), part(&IS.ss_name));
            }
        }
    } else {
        let (mut pid, mut name) = (None, None);
        for l in listening {
            match l.as_bytes().first() {
                Some(b'p') => pid = Some(&l[1..]),
                Some(b'c') => name = Some(&l[1..]),
                Some(b'n') => add(&l[1..], pid, name),
                _ => {}
            }
        }
    }
    let mut apps: Vec<App> = found.into_values().collect();
    apps.sort_by(|a, b| a.port.total_cmp(&b.port));
    apps
}

/// Asks a machine what listens on its ports.
pub async fn list_apps(machine: &dyn Machine) -> Result<Vec<App>, Fault> {
    let said = shared::ask(machine, &shared::plain_sh(&script())).await;
    if !said.out.contains("==") {
        return Err(Fault::new(said.kind, format!("could not list ports on the server (exit {})", said.code)));
    }
    Ok(parse_apps(&said.out, js::date_now()))
}
