//! Reads this computer. Linux has the same pages here as on a server. A Mac answers with small commands of its own.
use crate::pulse::{Raw, Reading, Rest, Times, parse_mac, parse_pulse};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::Instant};

const PAGES: [&str; 6] = ["uptime", "stat", "meminfo", "loadavg", "net/dev", "diskstats"];

/// Runs our own commands. Nothing when they said nothing or took longer than four seconds. One that failed does not spoil what the others said.
pub async fn run(command: &str) -> Option<String> {
    let mut sh = Command::new("/bin/sh");
    sh.args(["-c", command]).env("LC_ALL", "C").stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(4), sh.output()).await.ok()?.ok()?;
    (!output.stdout.is_empty()).then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The kernel's pages, put together the way the script on a server does it.
async fn pages(proc: &Path) -> String {
    let mut all = Vec::new();
    for page in PAGES {
        let text = tokio::fs::read(proc.join(page)).await.unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        // The script leaves out what is below the cores. Counted with them, it would make six cores thirteen.
        let cores = || text.lines().filter(|l| l.starts_with("cpu")).map(|l| format!("{l}\n")).collect();
        all.push(format!("@{}\n{}", page.rsplit('/').next().unwrap_or(page), if *page == *"stat" { cores() } else { text.to_string() }));
    }
    all.join("\n")
}

/// How long each core of this Mac has done what.
fn cpus() -> Vec<Times> {
    #[cfg(target_os = "macos")]
    if let Ok(all) = psutil::cpu::cpu_times_percpu() {
        use psutil::cpu::os::unix::CpuTimesExt;
        let ms = |d: Duration| d.as_millis() as f64;
        return all.iter().map(|c| Times { user: ms(c.user()), nice: ms(c.nice()), sys: ms(c.system()), idle: ms(c.idle()), irq: 0.0 }).collect();
    }
    Vec::new()
}

/// Looks at this computer again and again.
pub struct Eye {
    started: Instant,
    /// All of the memory. It does not change, so it is asked for once.
    total: Option<f64>,
}

impl Default for Eye {
    fn default() -> Self {
        Self { started: Instant::now(), total: None }
    }
}

impl Eye {
    /// Nothing when this computer could not be read. The next look then compares with the last good one.
    pub async fn look(&mut self, last: Option<&Raw>) -> Option<Reading> {
        if cfg!(target_os = "linux") {
            return parse_pulse(&pages(Path::new("/proc")).await, last);
        }
        if self.total.is_none() {
            self.total = run("sysctl -n hw.memsize").await.and_then(|t| t.trim().parse().ok());
        }
        let (out, total) = (run("vm_stat; netstat -ibn").await?, self.total?);
        Some(parse_mac(&out, &Rest { cpus: cpus(), total, t: self.started.elapsed().as_secs_f64() }, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The part for Linux, on any computer: a folder that looks like /proc, with one page missing.
    #[tokio::test]
    async fn reads_the_pages_of_linux() {
        let proc = std::env::temp_dir().join(format!("facts-proc-{}", std::process::id()));
        std::fs::create_dir_all(proc.join("net")).unwrap();
        let write = |name: &str, text: &str| std::fs::write(proc.join(name), text).unwrap();
        write("uptime", "100.50 200.00\n");
        write("stat", "cpu  100 0 0 900 0 0 0 0 0 0\ncpu0 100 0 0 900 0 0 0 0 0 0\nintr 5 1 2\nctxt 9\n");
        write("meminfo", "MemTotal: 8000 kB\nMemFree: 100 kB\nMemAvailable: 6000 kB\n");
        write("loadavg", "0.50 0.40 0.30 1/200 999\n");
        write("net/dev", "Inter-|\n face |bytes\n    lo: 9 1 0 0 0 0 0 0 9 1 0 0 0 0 0 0\n  eth0: 1000 1 0 0 0 0 0 0 500 1 0 0 0 0 0 0\n");
        let text = pages(&proc).await;
        std::fs::remove_dir_all(&proc).unwrap();
        assert!(text.starts_with("@uptime\n100.50 200.00\n\n@stat\ncpu ") && text.contains("\n@dev\nInter-|") && text.ends_with("\n@diskstats\n"), "{text}");
        let first = parse_pulse(&text, None).unwrap();
        assert_eq!((first.raw.t, first.raw.net.inward, first.now.is_none()), (100.5, 1000.0, true));
        let now = parse_pulse(&text.replace("100.50 ", "102.50 ").replace("eth0: 1000", "eth0: 5000"), Some(&first.raw)).unwrap().now.unwrap();
        assert_eq!((now.net.inward, now.memory.unwrap().used), (2000.0, 2000.0 * 1024.0));
        assert_eq!(now.cores.len(), 1);
    }
}
