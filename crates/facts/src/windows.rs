//! Reads this computer when it runs Windows. There is no shell to ask here, so a library asks the system.
use crate::{
    apps::{App, parse_apps},
    health::{Health, Space},
    js,
    pulse::{Core, Flow, Raw, Reading, Room, since},
    traffic::{Connections, parse_connections},
};
use std::{
    collections::{BTreeSet, HashSet},
    fmt::Write,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
use sysinfo::{Disks, MINIMUM_CPU_UPDATE_INTERVAL, Networks, Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Looks at this computer again and again.
pub struct Eye {
    system: Option<System>,
    networks: Option<Networks>,
    started: Instant,
    last: Instant,
    /// The library tells how busy each core was since the last time. Here that becomes the counters that others have, in seconds.
    cores: Vec<Core>,
}

impl Default for Eye {
    fn default() -> Self {
        let mut system = System::new().ok();
        system.iter_mut().for_each(System::refresh_cpu_usage);
        Self { system, networks: Networks::new_with_refreshed_list().ok(), started: Instant::now(), last: Instant::now(), cores: Vec::new() }
    }
}

impl Eye {
    pub async fn look(&mut self, last: Option<&Raw>) -> Option<Reading> {
        let system = self.system.as_mut()?;
        system.refresh_cpu_usage();
        system.refresh_memory();
        self.networks.iter_mut().for_each(|n| n.refresh(true));
        let spent = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        let busy: Vec<f64> = system.cpus().iter().map(|c| f64::from(c.usage()) / 100.0).collect();
        self.cores.resize(busy.len(), Core::default());
        for (core, busy) in self.cores.iter_mut().zip(busy) {
            core.all += spent;
            core.idle += spent * (1.0 - busy).clamp(0.0, 1.0);
        }
        let all = self.cores.iter().fold(Core::default(), |a, b| Core { all: a.all + b.all, idle: a.idle + b.idle });
        let total = system.total_memory() as f64;
        let memory = (total > 0.0).then(|| Room { total: Some(total), used: total - system.available_memory() as f64 });
        // One card can be listed several times, once for each part of the system that looks at what goes through it.
        let mut seen = HashSet::new();
        let mut net = Flow::default();
        for (_, card) in self.networks.iter().flat_map(|n| n.iter()).filter(|(_, c)| !c.mac_address().is_unspecified()) {
            if seen.insert((card.mac_address(), card.total_received(), card.total_transmitted())) {
                net.inward += card.total_received() as f64;
                net.out += card.total_transmitted() as f64;
            }
        }
        let cpu = [all].into_iter().chain(self.cores.iter().copied()).collect();
        Some(since(Raw { t: self.started.elapsed().as_secs_f64(), cpu, net, disk: Flow::default() }, last, memory, None))
    }
}

pub async fn health() -> Option<Health> {
    let mut system = System::new().ok()?;
    system.refresh_cpu_usage();
    tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50)).await;
    system.refresh_cpu_usage();
    system.refresh_memory();
    let cores = system.cpus().len() as f64;
    let whole = |part: f64| js::round(part * 100.0);
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
    let disks = Disks::new_with_refreshed_list().ok();
    let room = disks
        .iter()
        .flat_map(|d| d.iter())
        .find(|d| d.mount_point() == Path::new(&drive))
        .map(|d| Space { total: d.total_space() as f64, free: d.available_space() as f64 });
    let total = system.total_memory() as f64;
    (cores > 0.0).then(|| Health {
        load: js::round(f64::from(system.global_cpu_usage())).clamp(0.0, 100.0),
        cores,
        room,
        memory: (total > 0.0).then(|| whole(1.0 - system.available_memory() as f64 / total)),
        disk: room.filter(|r| r.total > 0.0).map(|r| whole(1.0 - r.free / r.total)),
        up: System::uptime().ok().map(|s| s as f64),
        os: System::long_os_version().unwrap_or_else(|_| "Windows".into()),
    })
}

/// A TCP connection of this computer: here, there, its state as Windows counts them, and the number of the program.
pub type Socket = (SocketAddr, SocketAddr, u32, u32);
const LISTENS: u32 = 2;
const ASKS: u32 = 3;
const OPEN: u32 = 5;

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").trim_end_matches('/').into()
}

fn look(all: &[Socket], what: ProcessRefreshKind) -> (Option<System>, Vec<Pid>) {
    let pids: Vec<Pid> = all.iter().map(|s| Pid::from_u32(s.3)).collect::<BTreeSet<_>>().into_iter().collect();
    let mut system = System::new().ok();
    system.iter_mut().for_each(|s| _ = s.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, what));
    (system, pids)
}

fn name_of(p: &Process) -> String {
    let name = p.name().to_string_lossy();
    name.strip_suffix(".exe").unwrap_or(&name).into()
}

/// What listens here, of what you started yourself: the services of the system are of no use in a browser.
pub fn own_apps(all: &[Socket]) -> Vec<App> {
    let all: Vec<Socket> = all.iter().filter(|s| s.2 == LISTENS).copied().collect();
    let (system, pids) = look(&all, ProcessRefreshKind::nothing().with_memory().with_cwd(UpdateKind::Always));
    // In the words of `lsof`, which are read already.
    let (mut first, mut about) = (String::from("lsof\n"), String::new());
    let now = js::date_now();
    for pid in pids {
        // The first session is the one of the services.
        let Some(p) = system.as_ref().and_then(|s| s.process(pid)).filter(|p| p.session_id().is_some_and(|s| s.as_u32() != 0)) else { continue };
        let _ = writeln!(first, "p{pid}\nc{}", name_of(p));
        all.iter().filter(|s| s.3 == pid.as_u32()).for_each(|s| _ = writeln!(first, "n{}", s.0));
        if let Some(cwd) = p.cwd() {
            let _ = writeln!(about, "p{pid}\nn{}", slashes(cwd));
        }
        let age = ((now / 1000.0) as u64).saturating_sub(p.start_time());
        let _ = writeln!(about, "{pid} {} {}:{:02}", p.memory() / 1024, age / 60, age % 60);
    }
    let home = std::env::var_os("USERPROFILE").map(|h| slashes(Path::new(&h))).unwrap_or_default();
    parse_apps(&format!("{first}==\n{about}home {home}\n"), now)
}

/// Every connection that this computer has open.
pub fn own_connections(all: &[Socket]) -> Connections {
    let (system, _) = look(all, ProcessRefreshKind::nothing());
    let mut text = String::from("ss\n");
    for (here, there, state, pid) in all {
        let state = match *state {
            LISTENS => "LISTEN",
            ASKS => "SYN-SENT",
            OPEN => "ESTAB",
            _ => continue,
        };
        let name = system.as_ref().and_then(|s| s.process(Pid::from_u32(*pid))).map(name_of).unwrap_or_default();
        let _ = writeln!(text, "{state} 0 0 {here} {there} ((\"{name}\"");
    }
    parse_connections(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sees_itself() {
        let (at, nobody, far) = ("127.0.0.1:50123".parse().unwrap(), "0.0.0.0:0".parse().unwrap(), "192.0.2.7:443".parse().unwrap());
        let (port, sockets) = (50123, [(at, nobody, LISTENS, std::process::id()), ("10.0.0.2:50200".parse().unwrap(), far, OPEN, std::process::id())]);
        let all = own_apps(&sockets);
        let me = all.iter().find(|a| a.port() == Some(port)).unwrap_or_else(|| panic!("{port} is not in {all:?}"));
        assert_eq!(me.pid.as_deref(), Some(std::process::id().to_string().as_str()));
        assert!(me.memory.unwrap() > 1e5 && !me.path.is_empty() && !me.path.contains('\\'), "{me:?}");
        let c = own_connections(&sockets);
        assert_eq!((c.ports.len(), c.live.len(), c.live[0].peer.as_str(), c.live[0].service), (1, 1, "192.0.2.7", "secure web"));
        assert!(!c.live[0].name.is_empty() && !c.live[0].name.ends_with(".exe"), "{c:?}");
        let h = health().await.unwrap();
        assert!(h.cores >= 1.0 && (0.0..=100.0).contains(&h.load) && h.room.is_some() && h.os.contains("Windows"), "{h:?}");
        let mut eye = Eye::default();
        let first = eye.look(None).await.unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let now = eye.look(Some(&first.raw)).await.unwrap().now.unwrap();
        assert!((0.0..=1.0).contains(&now.cpu) && now.cores.len() as f64 == h.cores && now.memory.unwrap().used > 1e8, "{now:?}");
    }
}
