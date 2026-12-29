//! Looks names up on the server through one long-running command. Nothing is installed or written there.
use crate::shared::{plain, quote};
use base::machine::{Fault, Kind, MOST, Machine};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    net::IpAddr,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::{Instant, sleep_until},
};

const SCRIPT: &str = r#"
t=; timeout 1 true 2>/dev/null && t='timeout 10'
if command -v getent >/dev/null 2>&1; then look() { $t getent ahosts "$1" | awk '{print $1}' | sort -u; }
else look() { $t python3 -c 'import socket,sys
for a in sorted({i[4][0] for i in socket.getaddrinfo(sys.argv[1],None)}): print(a)' "$1" 2>/dev/null; }; fi
echo ready
while IFS=' ' read -r id name; do ( printf '%s %s\n' "$id" "$(look "$name" | tr '\n' ' ')" ) & done"#;

// A page can ask for thousands of names. Only so many are looked up at once, each is given up after a while, and old answers make room for new ones.
const AT_ONCE: usize = 24;
const IN_LINE: usize = 600;
const KEPT: usize = 2000;
/// No list of addresses is longer than this.
const LINE: usize = 100_000;

#[derive(Debug, Clone, Copy)]
pub struct Times {
    /// How long an answer is good for.
    pub keep: Duration,
    /// How long the server has for one name.
    pub wait: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self { keep: Duration::from_secs(30), wait: Duration::from_secs(8) }
    }
}

type Answer = Result<Vec<String>, Fault>;

/// Looks up names as the server sees them. Dropping it ends the command on the server.
pub struct Resolver {
    ask: mpsc::UnboundedSender<(String, oneshot::Sender<Answer>)>,
    _desk: JoinSet<()>,
}

impl Resolver {
    pub fn new(machine: Arc<dyn Machine>) -> Self {
        Self::with(machine, Times::default())
    }

    pub fn with(machine: Arc<dyn Machine>, times: Times) -> Self {
        let (ask, asked) = mpsc::unbounded_channel();
        let mut desk = JoinSet::new();
        desk.spawn(Desk::new(machine, times).serve(asked));
        Self { ask, _desk: desk }
    }

    /// Every address of a name, as text. Empty when there is no such name.
    pub async fn lookup(&self, name: &str) -> Answer {
        if !valid(name) {
            return Ok(Vec::new());
        }
        let (tell, answer) = oneshot::channel();
        let _ = self.ask.send((name.into(), tell));
        answer.await.unwrap_or_else(|_| Err(failed(name, "failed")))
    }
}

fn valid(name: &str) -> bool {
    (1..=253).contains(&name.len()) && !name.starts_with('-') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn failed(name: &str, why: &str) -> Fault {
    Fault::new(Kind::Other, format!("lookup of {name} {why}"))
}

/// One name that is being looked up, with everybody who wants to know.
struct Job {
    name: String,
    tell: Vec<oneshot::Sender<Answer>>,
}

enum Kept {
    Asked(u64),
    Known(Vec<String>),
}

struct Entry {
    what: Kept,
    until: Instant,
    turn: u64,
}

/// What the command says: a line, or that it has ended. The number tells which run of it.
type Said = (u64, Option<String>);

/// Everything the resolver knows. One task owns it, so nothing here needs a lock.
struct Desk {
    machine: Arc<dyn Machine>,
    times: Times,
    next: u64,
    jobs: HashMap<u64, Job>,
    /// Jobs that the server has not been asked yet.
    line: VecDeque<u64>,
    /// Jobs that the server is working on, and when each is given up. The oldest is first.
    waiting: BTreeMap<u64, Instant>,
    cache: HashMap<String, Entry>,
    /// The names in the cache, oldest first.
    turns: BTreeMap<u64, String>,
    command: Option<mpsc::UnboundedSender<String>>,
    /// Counts how often the command was started.
    run: u64,
    talk: JoinSet<()>,
    said: mpsc::Sender<Said>,
    hears: mpsc::Receiver<Said>,
}

impl Desk {
    fn new(machine: Arc<dyn Machine>, times: Times) -> Self {
        let (said, hears) = mpsc::channel(64);
        Self {
            machine,
            times,
            next: 1,
            jobs: HashMap::new(),
            line: VecDeque::new(),
            waiting: BTreeMap::new(),
            cache: HashMap::new(),
            turns: BTreeMap::new(),
            command: None,
            run: 0,
            talk: JoinSet::new(),
            said,
            hears,
        }
    }

    async fn serve(mut self, mut asked: mpsc::UnboundedReceiver<(String, oneshot::Sender<Answer>)>) {
        loop {
            let first = self.waiting.first_key_value().map(|(id, until)| (*id, *until));
            let late = async {
                match first {
                    Some((id, until)) => {
                        sleep_until(until).await;
                        id
                    }
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                ask = asked.recv() => match ask {
                    Some((name, tell)) => self.lookup(name, tell),
                    None => return,
                },
                Some((run, said)) = self.hears.recv() => if run == self.run { self.hear(said) },
                id = late => self.settle(id, Err("timed out")),
            }
            self.ask_next();
        }
    }

    fn lookup(&mut self, name: String, tell: oneshot::Sender<Answer>) {
        let now = Instant::now();
        match self.cache.get(&name).filter(|e| e.until > now).map(|e| &e.what) {
            Some(Kept::Known(all)) => {
                let _ = tell.send(Ok(all.clone()));
                return;
            }
            Some(Kept::Asked(id)) => {
                if let Some(job) = self.jobs.get_mut(id) {
                    job.tell.push(tell);
                    return;
                }
            }
            None => {}
        }
        if self.line.len() >= IN_LINE {
            let _ = tell.send(Err(Fault::new(Kind::Other, format!("too many names at once, so {name} was not looked up"))));
            return;
        }
        let id = self.next;
        self.next += 1;
        self.line.push_back(id);
        self.jobs.insert(id, Job { name: name.clone(), tell: vec![tell] });
        self.forget(&name);
        self.turns.insert(id, name.clone());
        self.cache.insert(name, Entry { what: Kept::Asked(id), until: now + self.times.keep, turn: id });
        if self.cache.len() > KEPT
            && let Some((_, oldest)) = self.turns.pop_first()
        {
            self.cache.remove(&oldest);
        }
    }

    fn forget(&mut self, name: &str) {
        if let Some(old) = self.cache.remove(name) {
            self.turns.remove(&old.turn);
        }
    }

    /// Tells everybody how a lookup went.
    fn settle(&mut self, id: u64, answer: Result<Vec<String>, &str>) {
        self.waiting.remove(&id);
        let Some(job) = self.jobs.remove(&id) else { return };
        let mine = |e: &&mut Entry| matches!(e.what, Kept::Asked(asked) if asked == id);
        match &answer {
            Ok(all) => {
                if let Some(entry) = self.cache.get_mut(&job.name).filter(mine) {
                    entry.what = Kept::Known(all.clone());
                }
            }
            Err(_) => {
                if self.cache.get_mut(&job.name).filter(mine).is_some() {
                    self.forget(&job.name);
                }
            }
        }
        let answer = answer.map_err(|why| failed(&job.name, why));
        for tell in job.tell {
            let _ = tell.send(answer.clone());
        }
    }

    fn hear(&mut self, said: Option<String>) {
        let Some(line) = said else {
            self.command = None;
            for id in std::mem::take(&mut self.waiting).into_keys() {
                self.settle(id, Err("failed"));
            }
            return;
        };
        let mut words = line.split_whitespace();
        if let Some(id) = words.next().and_then(|w| w.parse().ok())
            && self.waiting.contains_key(&id)
        {
            self.settle(id, Ok(words.map(String::from).collect()));
        }
    }

    fn ask_next(&mut self) {
        while self.waiting.len() < AT_ONCE
            && let Some(id) = self.line.pop_front()
        {
            let Some(job) = self.jobs.get(&id) else { continue };
            self.waiting.insert(id, Instant::now() + self.times.wait);
            let ask = format!("{id} {}\n", job.name);
            let command = self.command.get_or_insert_with(|| {
                let (command, asks) = mpsc::unbounded_channel();
                self.run += 1;
                while self.talk.try_join_next().is_some() {}
                self.talk.spawn(talk(self.machine.clone(), self.run, asks, self.said.clone()));
                command
            });
            let _ = command.send(ask);
        }
    }
}

/// Runs the command on the server: passes on what is asked, and tells line by line what it says.
async fn talk(machine: Arc<dyn Machine>, run: u64, mut asks: mpsc::UnboundedReceiver<String>, said: mpsc::Sender<Said>) {
    if let Ok(running) = machine.start(&format!("sh -c {}", quote(SCRIPT))).await {
        let (mut from, mut to) = tokio::io::split(running.wire);
        let write = async {
            while let Some(ask) = asks.recv().await {
                if to.write_all(ask.as_bytes()).await.is_err() {
                    break;
                }
            }
            std::future::pending::<()>().await; // the end of what it says decides, also when it takes nothing any more
        };
        let read = async {
            let mut buf = Vec::new();
            while let Ok(1..) = from.read_buf(&mut buf).await {
                let whole = buf.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
                for line in buf[..whole].split_inclusive(|b| *b == b'\n') {
                    let _ = said.send((run, Some(String::from_utf8_lossy(line).into_owned()))).await;
                }
                buf.drain(..whole);
                if buf.len() > LINE {
                    break;
                }
            }
        };
        tokio::select! { () = write => {}, () = read => {} }
    }
    let _ = said.send((run, None)).await;
}

/// Asked in up to four ways, because small systems lack one or the other.
const OWN: &str = r#"(ip -o addr 2>/dev/null || ifconfig 2>/dev/null) | grep -oE 'inet6? (addr: ?)?[0-9a-fA-F.:]+' | sed 's/.*[ r]:* *//;s/^addr://'; hostname -I 2>/dev/null
awk '/32 host LOCAL/ { print last } { last = $2 }' /proc/net/fib_trie 2>/dev/null; awk '{ gsub(/..../, "&:", $1); print substr($1, 1, 39) }' /proc/net/if_inet6 2>/dev/null; true"#;

/// The server's own addresses. A request to them from inside skips the outside firewall, so Web must not use them.
/// `None` when no way gives an answer: every computer has at least its loopback address. An IPv4 address is always in its usual form.
pub async fn own_addresses(machine: &dyn Machine) -> Option<HashSet<IpAddr>> {
    let said = machine.run(&format!("sh -c {}", quote(OWN)), None, MOST).await.ok()?;
    let all: HashSet<IpAddr> = String::from_utf8_lossy(&said.out).split_whitespace().filter_map(|a| plain(a).parse().ok()).collect();
    if all.is_empty() { None } else { Some(all) }
}
