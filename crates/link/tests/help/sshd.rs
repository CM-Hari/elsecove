//! A private sshd on 127.0.0.1 with one-off keys and a config of its own. Nothing here reads or changes ~/.ssh or the Mac's own SSH server.
use super::{Temporary, soon, until};
use link::{News, Options, SshLink};
use std::{
    fs,
    net::Ipv4Addr,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::broadcast::Receiver,
    time::sleep,
};

pub struct Sshd {
    pub port: u16,
    pub dir: Temporary,
    child: Option<Child>,
}

fn output(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

impl Sshd {
    pub async fn new() -> Self {
        Self::with("", "").await
    }

    /// `more`: extra lines for the server's config. `secret`: what the person's key is locked with.
    pub async fn with(more: &str, secret: &str) -> Self {
        let (dir, port) = (Temporary::new(), free_port());
        let at = |name: &str| dir.path().join(name).display().to_string();
        for (name, secret) in [("host", ""), ("user", secret)] {
            let made = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", secret, "-f", &at(name)]).status().unwrap();
            assert!(made.success());
        }
        fs::copy(at("user.pub"), at("authorized_keys")).unwrap();
        fs::write(at("known_hosts"), format!("[127.0.0.1]:{port} {}", fs::read_to_string(at("host.pub")).unwrap())).unwrap();
        let server = [
            format!("Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nPidFile none\nUsePAM no", at("host"), at("authorized_keys")),
            format!("PasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\nSubsystem sftp internal-sftp\n{more}\n"),
        ];
        fs::write(at("sshd_config"), server.join("\n")).unwrap();
        let user = output("id", &["-un"]);
        let common = [
            format!("  HostName 127.0.0.1\n  Port {port}\n  User {}\n  IdentityFile {}\n  IdentityAgent none\n", user.trim(), at("user")),
            format!("  IdentitiesOnly yes\n  UserKnownHostsFile {}\n  StrictHostKeyChecking yes\n", at("known_hosts")),
        ]
        .concat();
        fs::write(at("ssh_config"), format!("Host direct\n{common}Host viajump\n{common}  ProxyJump direct\n")).unwrap();
        let mut sshd = Self { port, dir, child: None };
        sshd.run().await;
        sshd
    }

    pub async fn run(&mut self) {
        let log = fs::File::create(self.dir.path().join("log")).unwrap();
        let config = self.dir.path().join("sshd_config");
        let child = Command::new("/usr/sbin/sshd").args(["-D", "-e", "-f"]).arg(config).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).spawn();
        self.child = Some(child.unwrap());
        until("sshd listens", || self.log().contains("listening")).await;
    }

    /// Stops listening. Logins that are there already go on.
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.dir.path().join("log")).unwrap_or_default()
    }

    pub fn args(&self) -> Vec<String> {
        vec!["-F".into(), self.dir.path().join("ssh_config").display().to_string()]
    }

    pub fn options(&self) -> Options {
        Options { args: self.args(), batch: true, ..Options::default() }
    }

    pub async fn link(&self) -> SshLink {
        let link = SshLink::new("direct", self.options()).unwrap();
        soon(link.connect()).await.unwrap();
        link
    }

    /// Every process that serves a login right now.
    pub fn sessions(&self) -> Vec<i32> {
        let Some(main) = &self.child else { return Vec::new() };
        let children = |of: i32| -> Vec<i32> { output("pgrep", &["-P", &of.to_string()]).lines().filter_map(|l| l.parse().ok()).collect() };
        let first = children(main.id() as i32);
        let second: Vec<i32> = first.iter().flat_map(|p| children(*p)).collect();
        [first, second].concat()
    }
}

impl Drop for Sshd {
    fn drop(&mut self) {
        if self.child.is_some() {
            for pid in self.sessions() {
                signal(pid, "-CONT");
                signal(pid, "-TERM");
            }
        }
        self.stop();
    }
}

pub fn signal(pid: i32, signal: &str) {
    let _ = Command::new("/bin/kill").args([signal, &pid.to_string()]).stderr(Stdio::null()).status();
}

pub fn alive(pid: u32) -> bool {
    Command::new("/bin/kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()
}

/// Waits for a piece of news, whatever comes before it.
pub async fn hear(news: &mut Receiver<News>, what: impl Fn(&News) -> bool) -> News {
    tokio::time::timeout(Duration::from_secs(40), async {
        loop {
            let n = news.recv().await.unwrap();
            if what(&n) {
                return n;
            }
        }
    })
    .await
    .expect("no such news")
}

/// Stands between ssh and the server. The connections whose number is in `bad` trickle once the login is done, and those from `shut` on are refused.
pub struct Route {
    pub port: u16,
    pub seen: Arc<AtomicU32>,
    pub open: Arc<AtomicU32>,
    task: tokio::task::JoinHandle<()>,
}

impl Route {
    pub async fn new(to: u16, bad: &'static [u32], shut: u32) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen, open) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (count, now) = (seen.clone(), open.clone());
        let task = tokio::spawn(async move {
            while let Ok((c, _)) = listener.accept().await {
                let n = count.fetch_add(1, SeqCst);
                if n >= shut {
                    continue;
                }
                let now = now.clone();
                now.fetch_add(1, SeqCst);
                tokio::spawn(async move {
                    let up = TcpStream::connect((Ipv4Addr::LOCALHOST, to)).await.unwrap();
                    pass(c, up, bad.contains(&n)).await;
                    now.fetch_sub(1, SeqCst);
                });
            }
        });
        Self { port, seen, open, task }
    }

    /// The options that lead ssh through here.
    pub fn options(&self, sshd: &Sshd, patience: Duration) -> Options {
        let through = ["-o".into(), format!("Port={}", self.port), "-o".into(), format!("HostKeyAlias=[127.0.0.1]:{}", sshd.port)];
        Options { args: [through.to_vec(), sshd.args()].concat(), batch: true, patience, ..Options::default() }
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn pass(c: TcpStream, up: TcpStream, bad: bool) {
    let ((mut from_c, mut to_c), (mut from_up, mut to_up)) = (c.into_split(), up.into_split());
    let sent = AtomicU64::new(0);
    let down = async {
        let mut buf = vec![0; 65536];
        while let Ok(n @ 1..) = from_up.read(&mut buf).await {
            let slow = bad && sent.fetch_add(n as u64, SeqCst) + n as u64 >= 9000;
            for part in buf[..n].chunks(if slow { 2000 } else { 65536 }) {
                if slow {
                    sleep(Duration::from_millis(250)).await;
                }
                if to_c.write_all(part).await.is_err() {
                    return;
                }
            }
        }
    };
    tokio::select! { () = down => {}, _ = tokio::io::copy(&mut from_c, &mut to_up) => {} }
}
