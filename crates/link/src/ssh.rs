//! Logs in to a server and keeps that login alive. How a login is made stands in `login`.
use crate::{
    command::run,
    held,
    login::{self, Door, Login, Place, down},
};
use base::machine::{Fault, Kind, Later, MOST, Machine, Output, Running, Wire};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    sync::{broadcast, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

#[derive(Debug, Clone)]
pub struct Options {
    /// Given to every ssh that is started, before anything else.
    pub args: Vec<String>,
    /// Never ask for anything: fail instead.
    pub batch: bool,
    /// Added to ssh's environment. This is how the app shows ssh's questions itself. Without it, and without `batch`, ssh asks in the terminal.
    /// Only for the system's own ssh.
    pub env: Option<Vec<(String, String)>>,
    /// Shows a question and gives the answer. Without it, and where the system's own ssh is not used, nothing is asked.
    #[cfg(any(windows, feature = "direct"))]
    pub ask: Option<login::Asker>,
    /// Seconds between two signs of life. After three without an answer ssh gives up.
    pub alive_interval: u32,
    /// How long a login may take, with the time that a person needs to answer.
    pub connect_timeout: Duration,
    /// How long a new login has to deliver its first 32 KB before a spare one races it.
    pub patience: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            args: Vec::new(),
            batch: false,
            env: None,
            #[cfg(any(windows, feature = "direct"))]
            ask: None,
            alive_interval: 5,
            connect_timeout: Duration::from_secs(60),
            patience: Duration::from_millis(2500),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Up,
    Down,
    /// Connecting again failed, for this reason. It is tried again after a while.
    Retry(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Up,
    Down,
}

/// A connection to a server that comes back by itself. Dropping it logs out.
pub struct SshLink(Arc<Core>);

struct Core {
    host: String,
    options: Options,
    place: Place,
    now: Mutex<Now>,
    starting: tokio::sync::Mutex<()>,
    stopped: watch::Sender<bool>,
    news: broadcast::Sender<News>,
    reconnects: AtomicU32,
    replaced: AtomicU32,
}

struct Now {
    state: State,
    login: Option<Arc<Login>>,
    /// The control socket of the last login. It is kept when that login is gone, so that a terminal fails instead of finding another way.
    #[cfg_attr(any(windows, feature = "direct"), expect(dead_code, reason = "there is no socket to join"))]
    door: Door,
}

struct Made {
    login: Arc<Login>,
    door: Door,
}

impl SshLink {
    /// `host`: a name from the person's ssh config, or what `hosts::destination` gives.
    pub fn new(host: &str, options: Options) -> Result<Self, Fault> {
        if host.is_empty() || host.starts_with('-') {
            return Err(Fault::new(Kind::Other, "bad ssh host"));
        }
        let place = Place::new().map_err(|e| Fault::new(Kind::Other, format!("no folder for the connection could be made ({e})")))?;
        let now = Now { state: State::Idle, login: None, door: place.first() };
        Ok(Self(Arc::new(Core {
            host: host.into(),
            options,
            place,
            now: Mutex::new(now),
            starting: tokio::sync::Mutex::default(),
            stopped: watch::Sender::new(false),
            news: broadcast::Sender::new(64),
            reconnects: AtomicU32::new(0),
            replaced: AtomicU32::new(0),
        })))
    }

    /// Logs in. From then on the connection is kept, and made again when it drops.
    pub async fn connect(&self) -> Result<(), Fault> {
        let _one = self.0.starting.lock().await;
        if self.state() != State::Idle {
            return Ok(());
        }
        let login = self.0.connect().await?;
        tokio::spawn(keep(self.0.clone(), login));
        Ok(())
    }

    /// What happens to the connection from now on.
    pub fn news(&self) -> broadcast::Receiver<News> {
        self.0.news.subscribe()
    }

    pub fn state(&self) -> State {
        held(&self.0.now).state
    }

    /// The process number of the ssh that is logged in.
    pub fn pid(&self) -> Option<u32> {
        held(&self.0.now).login.as_ref()?.pid()
    }

    /// How often it was connected again, and how often a spare login was better than the first.
    pub fn reconnects(&self) -> u32 {
        self.0.reconnects.load(Relaxed)
    }

    pub fn replaced(&self) -> u32 {
        self.0.replaced.load(Relaxed)
    }

    /// For a terminal: the arguments for `ssh` that open a shell on this same login. If the login has gone it fails, rather than quietly making a new one.
    #[cfg(not(any(windows, feature = "direct")))]
    pub fn shell_args(&self) -> Vec<String> {
        login::shell_args(&self.0.host, &self.0.options, &login::text(&held(&self.0.now).door))
    }

    /// For a terminal: a shell on this same login, with this many columns and rows.
    #[cfg(any(windows, feature = "direct"))]
    pub async fn terminal(&self, size: (u16, u16)) -> Result<login::Terminal, Fault> {
        self.login()?.mux.terminal(size).await
    }

    fn login(&self) -> Result<Arc<Login>, Fault> {
        let now = held(&self.0.now);
        now.login.clone().filter(|_| now.state == State::Up).ok_or_else(down)
    }

    /// For add-ons: a service of the server on the same login, such as "sftp".
    pub async fn subsystem(&self, name: &str) -> Result<login::Session, Fault> {
        self.login()?.mux.subsystem(name).await
    }

    /// After the computer wakes, finds out now whether the connection survived, without waiting for ssh to time out.
    pub async fn check(&self) {
        self.check_within(Duration::from_secs(4)).await;
    }

    pub async fn check_within(&self, wait: Duration) {
        let Ok(login) = self.login() else { return };
        let answer = timeout(wait, run(&login.mux, "true", None, MOST)).await;
        let alive = matches!(answer, Ok(Ok(Output { code: Some(0), .. })));
        if !alive && self.login().is_ok_and(|now| Arc::ptr_eq(&now, &login)) {
            login.kill();
        }
    }

    /// Logs out for good.
    pub fn stop(&self) {
        self.0.stopped.send_replace(true);
        let mut now = held(&self.0.now);
        if let Some(login) = now.login.take() {
            now.state = State::Down;
            login.end();
        }
        drop(now);
        self.0.place.remove();
    }
}

impl Drop for SshLink {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Core {
    fn tell(&self, news: News) {
        let _ = self.news.send(news); // nobody has to listen
    }

    async fn connect(&self) -> Result<Arc<Login>, Fault> {
        let mut stopped = self.stopped.subscribe();
        let stop = || Fault::new(Kind::Other, "stopped");
        // Whatever is under way when it is stopped is dropped here, and that ends it.
        let best = tokio::select! {
            biased;
            _ = stopped.wait_for(|s| *s) => return Err(stop()),
            best = async { self.best(self.make(false).await?).await } => best?,
        };
        let mut now = held(&self.now);
        if *self.stopped.borrow() {
            return Err(stop());
        }
        *now = Now { state: State::Up, login: Some(best.login.clone()), door: best.door };
        drop(now);
        self.tell(News::Up);
        Ok(best.login)
    }

    async fn make(&self, spare: bool) -> Result<Made, Fault> {
        let door = self.place.next();
        let login = Login::make(&self.host, &self.options, door.clone(), spare).await?;
        Ok(Made { login: Arc::new(login), door })
    }

    /// Some connections lose a third of what they carry, and stay that way until they are closed, while the next one is fine.
    /// So each must first deliver 32 KB. If that takes too long, up to two spare logins race it, and the first to deliver is kept.
    async fn best(&self, first: Made) -> Result<Made, Fault> {
        let mut races = JoinSet::new();
        let mut all = Vec::new();
        enter(first, &mut races, &mut all);
        let mut spares = 0;
        let winner = loop {
            let won = timeout(self.options.patience, first_of(&mut races)).await.ok();
            if won.is_some() || spares == 2 {
                break won;
            }
            spares += 1;
            tokio::select! {
                biased;
                won = first_of(&mut races) => break Some(won),
                spare = self.make(true) => match spare {
                    Ok(spare) => enter(spare, &mut races, &mut all),
                    Err(_) => break None, // this server wants a password each time, so stay with the login the person made
                },
            }
        }
        .unwrap_or(0);
        drop(races);
        let best = all.swap_remove(winner);
        all.iter().for_each(|m| m.login.end());
        if winner != 0 {
            self.replaced.fetch_add(1, Relaxed);
        }
        if best.login.mux.closed() {
            best.login.end();
            return Err(Fault::new(Kind::Other, "ssh could not connect: the connection closed"));
        }
        Ok(best)
    }
}

fn enter(made: Made, races: &mut JoinSet<Option<usize>>, all: &mut Vec<Made>) {
    let (login, i) = (made.login.clone(), all.len());
    races.spawn(async move { login.delivers().await.then_some(i) });
    all.push(made);
}

/// The first login that delivers. One that fails is out of the race, and if all fail this never ends.
async fn first_of(races: &mut JoinSet<Option<usize>>) -> usize {
    while let Some(done) = races.join_next().await {
        if let Ok(Some(i)) = done {
            return i;
        }
    }
    std::future::pending().await
}

/// Waits until the login is gone, and then tries to make a new one until that works or the link is stopped.
async fn keep(core: Arc<Core>, mut login: Arc<Login>) {
    let mut stopped = core.stopped.subscribe();
    loop {
        login.mux.gone().await;
        login.end();
        {
            let mut now = held(&core.now);
            (now.state, now.login) = (State::Down, None);
        }
        core.tell(News::Down);
        let mut wait = Duration::from_millis(250);
        login = loop {
            tokio::select! {
                biased;
                _ = stopped.wait_for(|s| *s) => return,
                () = sleep(wait) => {}
            }
            core.reconnects.fetch_add(1, Relaxed);
            match core.connect().await {
                Ok(login) => break login,
                Err(_) if *core.stopped.borrow() => return,
                Err(e) => core.tell(News::Retry(e.words.lines().next().unwrap_or_default().into())),
            }
            wait = (wait * 2).min(Duration::from_secs(5));
        };
    }
}

impl Machine for SshLink {
    fn up(&self) -> bool {
        self.state() == State::Up
    }

    fn open<'a>(&'a self, host: &'a str, port: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async move { Ok(Box::new(self.login()?.mux.open(host, port).await?) as Box<dyn Wire>) })
    }

    /// It goes through the login directly. Starting an ssh program for each command would cost this computer more than the command costs the server.
    fn run<'a>(&'a self, command: &'a str, input: Option<&'a [u8]>, most: usize) -> Later<'a, Result<Output, Fault>> {
        Box::pin(async move { run(&self.login()?.mux, command, input, most).await })
    }

    fn start<'a>(&'a self, command: &'a str) -> Later<'a, Result<Running, Fault>> {
        Box::pin(async move {
            let session = self.login()?.mux.exec(command).await?;
            Ok(Running { wire: Box::new(session.channel), ended: session.ended })
        })
    }

    fn service<'a>(&'a self, name: &'a str) -> Later<'a, Result<Running, Fault>> {
        Box::pin(async move {
            let session = self.login()?.mux.subsystem(name).await?;
            Ok(Running { wire: Box::new(session.channel), ended: session.ended })
        })
    }
}
