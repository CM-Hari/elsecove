//! What a machine is doing right now: processor, memory, disk and network, and what kind of machine it is.
//! A Linux machine is read from the kernel's own pages, by one small loop that ends with the connection. Command lines are never read, because they can contain passwords.
use crate::{
    js::{self, pattern},
    own, shared,
};
use base::machine::{Fault, Machine, Running};
use regex::Regex;
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    task::JoinHandle,
    time::{Instant, sleep, sleep_until},
};

/// How often a server is read, in seconds, and how often this computer is.
pub const SERVER_EVERY: u32 = 2;
pub const OWN_EVERY: u32 = 3;

// It is read every two seconds, so one program reads all the pages in one go.
const PICK: &str = r#"FNR==1{n=FILENAME;sub(/.*\//,"",n);print "@"n} (n!="stat"||/^cpu/)&&(n!="meminfo"||/^(MemTotal|MemFree|MemAvailable|Buffers|Cached|SwapTotal|SwapFree):/)"#;
const FACTS: &str = r#"export LC_ALL=C; [ -r /etc/os-release ] && . /etc/os-release; echo "os ${PRETTY_NAME:-$(uname -s)}"; echo "id $ID"; echo "kernel $(uname -r)"; echo "arch $(uname -m)"; echo "host $(uname -n)"; echo "user $(id -un)"; echo "uid $(id -u)"; echo "home $HOME"; echo "shell $SHELL"; echo "cores $(grep -c ^processor /proc/cpuinfo)"; echo "chip $(grep -m1 -E "^(model name|Model|Hardware)" /proc/cpuinfo | cut -d: -f2-)"; echo "virt $(systemd-detect-virt 2>/dev/null)"; echo "zone $(date +%z)"; echo "now $(date +%s)"; echo "up $(cut -d" " -f1 /proc/uptime)"; echo "init $(cat /proc/1/comm 2>/dev/null)"; for t in systemctl journalctl docker podman rg locate inotifywait nvidia-smi soffice libreoffice python3 ffmpeg tar zip unzip git; do command -v $t >/dev/null 2>&1 && echo "has $t"; done; df -PkT 2>/dev/null | tail -n +2 | sed "s/^/disk /""#;

fn looping(every: u32) -> String {
    format!(
        r#"export LC_ALL=C; h=$(cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null); while :; do awk '{PICK}' /proc/uptime /proc/stat /proc/meminfo /proc/loadavg /proc/net/dev /proc/diskstats 2>/dev/null; [ -n "$h" ] && {{ echo @heat; cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null; }}; echo @end; sleep {every} || exit; done"#
    )
}

fn sh(script: &str) -> String {
    format!("sh -c {}", shared::quote(script))
}

// ---- what kind of machine it is ----

/// A disk, in bytes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Disk {
    pub from: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(serialize_with = "js::write")]
    pub total: f64,
    #[serde(serialize_with = "js::write")]
    pub used: f64,
    #[serde(serialize_with = "js::write")]
    pub free: f64,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Fact {
    Word(String),
    Number(f64),
}

/// What a machine says about itself. A fact it did not mention is missing, and they stay in the order in which they came.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// The programs that are there, each once.
    pub has: Vec<String>,
    pub disks: Vec<Disk>,
    said: Vec<(&'static str, Fact)>,
}

const WORDS: [&str; 12] = ["os", "id", "kernel", "arch", "host", "user", "home", "shell", "chip", "virt", "zone", "init"];
const NUMBERS: [&str; 4] = ["uid", "cores", "now", "up"];

impl Facts {
    /// One of `os id kernel arch host user home shell chip virt zone init`.
    pub fn word(&self, name: &str) -> Option<&str> {
        self.said.iter().find_map(|(n, f)| match f {
            Fact::Word(w) if *n == name => Some(w.as_str()),
            _ => None,
        })
    }

    /// One of `uid cores now up`.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.said.iter().find_map(|(n, f)| match f {
            Fact::Number(x) if *n == name => Some(*x),
            _ => None,
        })
    }

    fn say(&mut self, name: &'static str, fact: Fact) {
        match self.said.iter_mut().find(|(n, _)| *n == name) {
            Some((_, old)) => *old = fact,
            None => self.said.push((name, fact)),
        }
    }
}

impl Serialize for Facts {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("has", &self.has)?;
        map.serialize_entry("disks", &self.disks)?;
        for (name, fact) in &self.said {
            match fact {
                Fact::Word(w) => map.serialize_entry(name, w)?,
                Fact::Number(n) => map.serialize_entry(name, &js::json(*n))?,
            }
        }
        map.end()
    }
}

fn disk(text: &str) -> Option<Disk> {
    let w = js::words(text);
    let bytes = |i: usize| js::number(w[i]) * 1024.0;
    let real = |kind: &str| !matches!(kind, "tmpfs" | "devtmpfs" | "overlay" | "squashfs" | "efivarfs" | "ramfs") && !kind.starts_with("fuse.");
    (w.len() >= 7 && js::truthy(bytes(2)) && real(w[1])).then(|| Disk {
        from: w[0].into(),
        kind: w[1].into(),
        total: bytes(2),
        used: bytes(3),
        free: bytes(4),
        at: w[6..].join(" "),
    })
}

pub fn parse_facts(out: &str) -> Facts {
    let (mut facts, mut seen) = (Facts::default(), HashSet::new());
    for l in out.split('\n') {
        let (key, rest) = l.split_once(' ').unwrap_or((l, ""));
        let value = js::trim(rest);
        if key == "has" {
            if seen.insert(value) {
                facts.has.push(value.into());
            }
        } else if key == "disk" {
            facts.disks.extend(disk(value));
        } else if let Some(name) = WORDS.into_iter().find(|n| *n == key) {
            facts.say(name, Fact::Word(value.into()));
        } else if let Some(name) = NUMBERS.into_iter().find(|n| *n == key) {
            facts.say(name, Fact::Number(js::or_zero(js::number(value))));
        }
    }
    facts
}

/// Asks a machine what it is.
pub async fn facts(machine: &dyn Machine) -> Result<Facts, Fault> {
    let said = machine.run(&sh(FACTS), None, 4 << 20).await?;
    Ok(parse_facts(&String::from_utf8_lossy(&said.out)))
}

// ---- what it is doing ----

/// How long a core has been counting, and how much of that it had nothing to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Core {
    #[serde(serialize_with = "js::write")]
    pub all: f64,
    #[serde(serialize_with = "js::write")]
    pub idle: f64,
}

/// Bytes in and out: counted since the machine was started, or per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Flow {
    #[serde(rename = "in", serialize_with = "js::write")]
    pub inward: f64,
    #[serde(serialize_with = "js::write")]
    pub out: f64,
}

/// The counters of one reading. All cores together come first in `cpu`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Raw {
    /// Seconds, from any start.
    #[serde(serialize_with = "js::write")]
    pub t: f64,
    pub cpu: Vec<Core>,
    pub net: Flow,
    pub disk: Flow,
}

/// In bytes. A machine that does not say how much there is has no `total`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Room {
    #[serde(serialize_with = "js::write_some", skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    #[serde(serialize_with = "js::write")]
    pub used: f64,
}

/// What only Linux tells.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct More {
    pub swap: Room,
    #[serde(serialize_with = "js::write_all")]
    pub load: Vec<f64>,
    /// How many programs run, of how many: `1/200`.
    pub running: String,
    #[serde(serialize_with = "js::write")]
    pub up: f64,
    /// The hottest part, in degrees Celsius.
    #[serde(serialize_with = "js::write_some")]
    pub heat: Option<f64>,
}

/// What happened between two readings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Now {
    /// From 0 to 1, all cores together and each by itself.
    #[serde(serialize_with = "js::write")]
    pub cpu: f64,
    #[serde(serialize_with = "js::write_all")]
    pub cores: Vec<f64>,
    pub memory: Option<Room>,
    #[serde(flatten)]
    pub more: Option<More>,
    pub net: Flow,
    pub disk: Flow,
}

/// One reading. The first one has nothing to compare with, so it has no `now`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    pub raw: Raw,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<Now>,
}

pub(crate) fn since(raw: Raw, last: Option<&Raw>, memory: Option<Room>, more: Option<More>) -> Reading {
    let now = last.map(|last| {
        let dt = raw.t - last.t;
        let busy = |i: usize| match (raw.cpu.get(i), last.cpu.get(i)) {
            (Some(a), Some(b)) if a.all <= b.all => 0.0, // a counter that went backwards
            (Some(a), Some(b)) => js::within(0.0, 1.0 - (a.idle - b.idle) / (a.all - b.all), 1.0),
            _ => 0.0,
        };
        let per = |a: f64, b: f64| if dt > 0.0 { js::within(0.0, (a - b) / dt, f64::INFINITY) } else { 0.0 };
        let flow = |a: Flow, b: Flow| Flow { inward: per(a.inward, b.inward), out: per(a.out, b.out) };
        Now { cpu: busy(0), cores: (1..raw.cpu.len()).map(busy).collect(), memory, more, net: flow(raw.net, last.net), disk: flow(raw.disk, last.disk) }
    });
    Reading { raw, now }
}

struct Patterns {
    dev: Regex,
    inner: Regex,
    disk: Regex,
    page: Regex,
    vm: [Regex; 4],
    card: Regex,
}

static IS: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    dev: pattern(r"^\s*([^:\s]+):\s*(.+)"),
    inner: pattern("^(lo|veth|docker|br-|virbr|cni|flannel|tun|tap|wg)"),
    disk: pattern(r"^(sd[a-z]+|vd[a-z]+|xvd[a-z]+|hd[a-z]+|nvme\d+n\d+|mmcblk\d+)$"),
    page: pattern(r"page size of (\d+)"),
    vm: ["Anonymous pages", "Pages purgeable", "Pages wired down", "Pages occupied by compressor"].map(|k| js::line_pattern(&format!(r"{k}:\s+(\d+)"))),
    card: pattern(r"^en\d+\*?\s.*<Link#"),
});

/// `+list[i]`
fn nth(list: &[&str], i: usize) -> f64 {
    list.get(i).map_or(f64::NAN, |w| js::number(w))
}

/// Turns the pages of a Linux machine into a reading. `last` is the `raw` of the one before.
pub fn parse_pulse(text: &str, last: Option<&Raw>) -> Option<Reading> {
    let (mut parts, mut key) = (HashMap::<&str, Vec<&str>>::new(), "");
    for l in text.split('\n') {
        if let Some(k) = l.strip_prefix('@') {
            key = k;
            parts.insert(k, Vec::new());
        } else if !l.is_empty() {
            parts.entry(key).or_default().push(l);
        }
    }
    let part = |k: &str| parts.get(k).map_or(&[][..], |l| &l[..]);
    let t = part("uptime").first().map_or(f64::NAN, |l| js::parse_float(l));
    if !t.is_finite() || part("stat").is_empty() {
        return None;
    }
    let count = |l: &&str| {
        let w: Vec<f64> = js::words(l).into_iter().skip(1).map(js::number).collect();
        let idle = |i: usize| w.get(i).copied().map_or(0.0, js::or_zero);
        Core { all: w.iter().take(8).fold(0.0, |a, b| a + b), idle: idle(3) + idle(4) }
    };
    let cpu = part("stat").iter().map(count).collect();
    let mem: HashMap<&str, f64> = part("meminfo")
        .iter()
        .map(|l| {
            let mut w = l.split(':');
            (w.next().unwrap_or_default(), w.next().map_or(f64::NAN, js::parse_int) * 1024.0)
        })
        .collect();
    let kept = |k: &str| mem.get(k).copied().map_or(0.0, js::or_zero);
    let free = mem.get("MemAvailable").copied().unwrap_or_else(|| mem.get("MemFree").copied().unwrap_or(f64::NAN) + kept("Buffers") + kept("Cached"));
    let (total, swap) = (mem.get("MemTotal").copied(), kept("SwapTotal"));
    let mut net = Flow::default();
    for (_, [name, rest]) in part("dev").iter().filter_map(|l| IS.dev.captures(l)).map(|c| c.extract()) {
        if !IS.inner.is_match(name) {
            let w = js::words(rest);
            net.inward += nth(&w, 0);
            net.out += nth(&w, 8);
        }
    }
    let mut disk = Flow::default();
    for w in part("diskstats").iter().map(|l| js::words(l)) {
        // whole disks only, or their parts would count twice
        if w.get(2).is_some_and(|n| IS.disk.is_match(n)) {
            disk.inward += nth(&w, 5) * 512.0;
            disk.out += nth(&w, 9) * 512.0;
        }
    }
    let load: Vec<&str> = part("loadavg").first().copied().unwrap_or_default().split(' ').take(4).collect();
    let heat = part("heat").iter().map(|x| js::number(x) / 1000.0).filter(|x| *x > 0.0 && *x < 130.0).reduce(f64::max);
    let more = More {
        swap: Room { total: Some(swap), used: swap - kept("SwapFree") },
        load: load.iter().take(3).map(|x| js::number(x)).collect(),
        running: load.get(3).copied().unwrap_or_default().into(),
        up: t,
        heat,
    };
    Some(since(Raw { t, cpu, net, disk }, last, Some(Room { total, used: total.unwrap_or(f64::NAN) - free }), Some(more)))
}

/// How long a core of a Mac has done what, in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Times {
    pub user: f64,
    pub nice: f64,
    pub sys: f64,
    pub idle: f64,
    pub irq: f64,
}

/// What a Mac's commands leave out: its cores, all of its memory in bytes, and the time in seconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rest {
    pub cpus: Vec<Times>,
    pub total: f64,
    pub t: f64,
}

/// Reads what `vm_stat; netstat -ibn` says on a Mac.
/// "Used" is what Activity Monitor calls it: what programs hold, what the system holds, and what is squeezed together. Files kept handy do not count.
pub fn parse_mac(out: &str, rest: &Rest, last: Option<&Raw>) -> Reading {
    let first = |r: &Regex| r.captures(out).map_or(f64::NAN, |c| js::number(&c[1]));
    let [programs, purgeable, wired, squeezed] = IS.vm.each_ref().map(first);
    let used = (programs - purgeable + wired + squeezed) * first(&IS.page);
    let mut net = Flow::default();
    for l in out.split('\n').filter(|l| IS.card.is_match(l)) {
        let w = js::words(l);
        let from_end = |n: usize| w.len().checked_sub(n).map_or(0.0, |i| js::or_zero(nth(&w, i)));
        net.inward += from_end(5);
        net.out += from_end(2);
    }
    let cores: Vec<Core> = rest.cpus.iter().map(|c| Core { all: c.user + c.nice + c.sys + c.idle + c.irq, idle: c.idle }).collect();
    let all = cores.iter().fold(Core::default(), |a, b| Core { all: a.all + b.all, idle: a.idle + b.idle });
    let cpu = [all].into_iter().chain(cores).collect();
    let memory = used.is_finite().then_some(Room { total: Some(rest.total), used });
    since(Raw { t: rest.t, cpu, net, disk: Flow::default() }, last, memory, None)
}

// ---- reading it again and again ----

/// Goes on until it is stopped or dropped.
pub struct Watching {
    task: JoinHandle<Option<u32>>,
    over: Option<Option<u32>>,
}

impl Watching {
    fn start(work: impl Future<Output = Option<u32>> + Send + 'static) -> Self {
        Self { task: tokio::spawn(work), over: None }
    }

    pub fn stop(&self) {
        self.task.abort();
    }

    /// Waits until it is over, also when nobody stopped it. Gives the command's result if there is one.
    pub async fn ended(&mut self) -> Option<u32> {
        if self.over.is_none() {
            self.over = Some((&mut self.task).await.ok().flatten()); // a task can be waited for only once
        }
        self.over.flatten()
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop();
    }
}

const END: &[u8] = b"@end\n";
/// A reading is much smaller. What gets longer than this without an end is thrown away.
const LONGEST: usize = 1 << 20;

/// Cuts what a machine says into readings.
#[derive(Default)]
struct Cutter(Vec<u8>);

impl Cutter {
    fn feed(&mut self, bytes: &[u8], mut each: impl FnMut(&str)) {
        let mut from = self.0.len().saturating_sub(END.len() - 1); // what is before was looked at already
        self.0.extend_from_slice(bytes);
        let mut start = 0;
        while let Some(i) = self.0[from..].windows(END.len()).position(|w| w == END) {
            each(&String::from_utf8_lossy(&self.0[start..from + i]));
            start = from + i + END.len();
            from = start;
        }
        self.0.drain(..start);
        if self.0.len() > LONGEST {
            self.0.clear();
        }
    }
}

async fn follow(running: Running, mut tell: impl FnMut(Now) + Send) -> Option<u32> {
    let Running { mut wire, mut ended } = running;
    let (mut cutter, mut last, mut chunk) = (Cutter::default(), None::<Raw>, vec![0; 32768]);
    let (mut code, mut late) = (None, Instant::now());
    loop {
        tokio::select! {
            read = wire.read(&mut chunk) => match read {
                Ok(n @ 1..) => cutter.feed(&chunk[..n], |text| {
                    if let Some(r) = parse_pulse(text, last.as_ref()) {
                        last = Some(r.raw);
                        r.now.into_iter().for_each(&mut tell);
                    }
                }),
                _ => break,
            },
            result = &mut ended, if code.is_none() => (code, late) = (Some(result), Instant::now() + Duration::from_secs(1)),
            // The command is over, but something it left behind may keep the connection open.
            () = sleep_until(late), if code.is_some() => break,
        }
    }
    drop(wire);
    match code {
        Some(code) => code,
        None => tokio::time::timeout(Duration::from_secs(3), ended).await.ok().flatten(),
    }
}

/// Reads a server every few seconds and calls `tell` for each reading but the first.
pub async fn watch(machine: &dyn Machine, every: u32, tell: impl FnMut(Now) + Send + 'static) -> Result<Watching, Fault> {
    let running = machine.start(&sh(&looping(every))).await?;
    Ok(Watching::start(follow(running, tell)))
}

/// The same for this computer. The first readings come faster, so that the line on the start page has a beginning.
pub fn watch_own(every: u32, mut tell: impl FnMut(Now) + Send + 'static) -> Watching {
    Watching::start(async move {
        let (mut eye, mut last) = (own::Eye::default(), None::<Raw>);
        let mut waits = [400, 1000, 1000, 1000, 1000].into_iter();
        loop {
            if let Some(r) = eye.look(last.as_ref()).await {
                last = Some(r.raw);
                r.now.into_iter().for_each(&mut tell);
            }
            sleep(Duration::from_millis(waits.next().unwrap_or(u64::from(every) * 1000))).await;
        }
    })
}
