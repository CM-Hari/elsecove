//! How busy a machine is. Read with ordinary commands, nothing is installed.
use crate::{
    js::{self, line_pattern, pattern},
    own, shared,
};
use base::machine::{Fault, Kind, Machine};
use regex::Regex;
use serde::Serialize;
use std::{path::Path, sync::LazyLock};

const SCRIPT: &str = r#"cat /proc/loadavg; nproc; grep -E "^(MemTotal|MemAvailable)" /proc/meminfo; df -Pk / | tail -1; cat /proc/uptime; (. /etc/os-release && echo "os $PRETTY_NAME")"#;

/// A disk, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Space {
    #[serde(serialize_with = "js::write")]
    pub total: f64,
    #[serde(serialize_with = "js::write")]
    pub free: f64,
}

/// As JSON it is what the screens read as `here.health`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Health {
    /// From 0 to 100, like `memory` and `disk`.
    #[serde(serialize_with = "js::write")]
    pub load: f64,
    #[serde(serialize_with = "js::write")]
    pub cores: f64,
    pub room: Option<Space>,
    #[serde(serialize_with = "js::write_some")]
    pub memory: Option<f64>,
    #[serde(serialize_with = "js::write_some")]
    pub disk: Option<f64>,
    /// In seconds.
    #[serde(serialize_with = "js::write_some")]
    pub up: Option<f64>,
    pub os: String,
}

struct Patterns {
    total: Regex,
    free: Regex,
    full: Regex,
    disk: Regex,
    up: Regex,
    os: Regex,
}

static IS: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    total: line_pattern(r"MemTotal:\s+(\d+)"),
    free: line_pattern(r"MemAvailable:\s+(\d+)"),
    full: pattern(r"\s\d+%\s"),
    disk: pattern(r"(\d+)%"),
    up: pattern(r"^(\d+\.\d+) \d+\.\d+$"),
    os: line_pattern("os (.+)"),
});

/// The busy part of the cores, as a whole number of at most 100.
fn share(load: f64, cores: f64) -> f64 {
    let n = js::round(load / cores * 100.0);
    if n.is_nan() { n } else { n.min(100.0) }
}

/// Reads the answer to the script. Nothing when it is not from a Linux machine.
pub fn parse_health(out: &str) -> Option<Health> {
    let l: Vec<&str> = out.split('\n').collect();
    let load = l.first().map_or(f64::NAN, |x| js::parse_float(x));
    let cores = l.get(1).map_or(f64::NAN, |x| js::number(x));
    if !load.is_finite() || !js::truthy(cores) {
        return None;
    }
    let one = |r: &Regex, text: &str| r.captures(text).map(|c| c[1].to_owned());
    let kb = |r: &Regex| one(r, out).map_or(f64::NAN, |n| js::number(&n));
    let (total, free) = (kb(&IS.total), kb(&IS.free));
    let df = l.iter().find(|x| IS.full.is_match(x)).copied().unwrap_or_default();
    let w = js::words(df);
    let size = |i: usize| w.get(i).map_or(f64::NAN, |n| js::number(n));
    Some(Health {
        load: share(load, cores),
        cores,
        room: js::truthy(size(1)).then(|| Space { total: size(1) * 1024.0, free: size(3) * 1024.0 }),
        memory: js::truthy(total).then(|| js::round((1.0 - free / total) * 100.0)),
        disk: one(&IS.disk, df).map(|n| js::number(&n)),
        up: l.iter().find_map(|x| one(&IS.up, x)).map(|n| js::number(&n)),
        os: one(&IS.os, out).unwrap_or_default(),
    })
}

/// Asks a machine how busy it is. Nothing when it does not say, as servers that are not Linux.
pub async fn health(machine: &dyn Machine) -> Option<Health> {
    parse_health(&shared::ask(machine, &shared::plain_sh(SCRIPT)).await.out)
}

/// The figures of a disk from the last line of `df -Pk`: how full it is, and how much there is.
#[cfg_attr(windows, allow(dead_code))]
fn disk_of(df: &str) -> (Option<f64>, Option<Space>) {
    let w = js::words(df.trim_end().rsplit('\n').next().unwrap_or_default());
    // The device can have spaces in its name, so the figures are found by the one that ends in %.
    let Some(i) = w.iter().position(|x| x.ends_with('%')).filter(|i| *i >= 4) else { return (None, None) };
    let (total, free) = (js::number(w[i - 3]), js::number(w[i - 1]));
    if !js::truthy(total) || !free.is_finite() {
        return (None, None);
    }
    (Some(js::round((1.0 - free / total) * 100.0)), Some(Space { total: total * 1024.0, free: free * 1024.0 }))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const DISK: &str = "df -Pk /System/Volumes/Data 2>/dev/null || df -Pk /";

/// What a Mac says to `sysctl -n vm.loadavg hw.logicalcpu kern.boottime; date +%s; sw_vers -productVersion` and to `df`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_mac(out: &str) -> Option<Health> {
    let mut l = out.lines();
    let load = js::parse_float(l.next()?.trim_start_matches(['{', ' '])); // { 1.20 0.90 0.80 }
    let cores = js::number(l.next()?);
    let started = js::parse_float(l.next()?.strip_prefix("{ sec = ")?);
    let up = js::number(l.next()?) - started;
    // The original always shows three parts, also of a version that Apple writes as 27.3.
    let version = l.next()?.trim();
    let version = format!("{version}{}", ".0".repeat(2usize.saturating_sub(version.matches('.').count())));
    let (disk, room) = disk_of(&l.collect::<Vec<_>>().join("\n"));
    let good = load.is_finite() && js::truthy(cores) && up.is_finite();
    // macOS counts files it is only keeping handy as used memory, so its own figure would always look full. Leave it out there.
    good.then(|| Health { load: share(load, cores), cores, room, memory: None, disk, up: Some(up), os: format!("macOS {version}") })
}

/// The same for Linux, from the kernel's pages in `proc`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_linux(proc: &Path, df: &str) -> Option<Health> {
    let page = |name: &str| std::fs::read(proc.join(name)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let memory = page("meminfo");
    let kb = |name: &str| memory.lines().find_map(|l| l.strip_prefix(name)).map_or(f64::NAN, js::parse_int);
    let cores = page("stat").lines().filter(|l| l.strip_prefix("cpu").is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))).count() as f64;
    let (load, up) = (js::parse_float(&page("loadavg")), js::parse_float(&page("uptime")));
    let (disk, room) = disk_of(df);
    let used = js::round((1.0 - kb("MemAvailable:") / kb("MemTotal:")) * 100.0);
    let good = load.is_finite() && js::truthy(cores) && up.is_finite();
    good.then(|| Health { load: share(load, cores), cores, room, memory: Some(used).filter(|u| u.is_finite()), disk, up: Some(up), os: "Linux".into() })
}

/// How busy this computer is. When it cannot be read, keep what you had.
pub async fn own_health() -> Result<Health, Fault> {
    #[cfg(windows)]
    let found = own::health().await;
    #[cfg(target_os = "linux")]
    let found = parse_linux(Path::new("/proc"), &own::run("df -Pk /").await.unwrap_or_default());
    #[cfg(target_os = "macos")]
    let found = {
        let ask = format!("sysctl -n vm.loadavg hw.logicalcpu kern.boottime; date +%s; sw_vers -productVersion; {DISK}");
        own::run(&ask).await.as_deref().and_then(parse_mac)
    };
    found.ok_or_else(|| Fault::new(Kind::Other, "this computer did not say how busy it is"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_mac_says() {
        let text = "{ 1.20 0.90 0.80 }\n4\n{ sec = 1798000000, usec = 236907 } Wed Dec 23 16:48:44 2026\n1798000500\n27.3\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000 100 250 29% /System/Volumes/Data\n";
        let json = |h: Option<Health>| serde_json::to_string(&h).unwrap();
        assert_eq!(
            json(parse_mac(text)),
            r#"{"load":30,"cores":4,"room":{"total":1024000,"free":256000},"memory":null,"disk":75,"up":500,"os":"macOS 27.3.0"}"#
        );
        let far = text.replace("/dev/disk3s5", "//ana@files/big share").replace("27.3\n", "26.1.2\n");
        assert!(json(parse_mac(&far)).ends_with(r#""disk":75,"up":500,"os":"macOS 26.1.2"}"#));
        assert!(json(parse_mac(&text[..text.find("Filesystem").unwrap()])).contains(r#""room":null,"memory":null,"disk":null"#));
        assert_eq!(["", "x\n", "{ 1.0 }\n4\n", &text[..60]].map(parse_mac), [const { None }; 4]);
    }

    /// The part for Linux, on any computer: a folder that looks like /proc.
    #[test]
    fn reads_the_pages_of_linux() {
        let proc = std::env::temp_dir().join(format!("facts-health-{}", std::process::id()));
        std::fs::create_dir_all(&proc).unwrap();
        for (name, text) in [
            ("loadavg", "1.20 0.90 0.80 2/300 4000\n"),
            ("stat", "cpu  1 2\ncpu0 1\ncpu1 1\nintr 5\n"),
            ("meminfo", "MemTotal:  8000 kB\nMemAvailable:  6000 kB\n"),
            ("uptime", "90000.10 1000.20\n"),
        ] {
            std::fs::write(proc.join(name), text).unwrap();
        }
        let health = parse_linux(&proc, "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 1000000 640000 360000 64% /\n");
        std::fs::remove_dir_all(&proc).unwrap();
        assert_eq!(
            serde_json::to_string(&health).unwrap(),
            r#"{"load":60,"cores":2,"room":{"total":1024000000,"free":368640000},"memory":25,"disk":64,"up":90000.1,"os":"Linux"}"#
        );
        assert_eq!(parse_linux(&proc, ""), None);
    }
}
