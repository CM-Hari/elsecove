//! One login to a server, made by this app itself. Windows' own ssh cannot share a login, so there it only reads the person's config,
//! and the connection comes from the library `russh`. Known servers, keys and agents are the same ones that ssh uses.
//! It offers what `login.rs` and `mux.rs` offer elsewhere. With the feature `direct` it can also be tested on a Mac or on Linux.
mod channel;
mod known;
mod settings;
mod sign;
mod wire;

pub use channel::{Channel, Session, Terminal};

use crate::{command::run, held, hosts, ssh::Options};
use base::machine::{Fault, Kind, Later, Output, Wire};
use known::Verdict;
use russh::{
    ChannelMsg, ChannelOpenFailure,
    client::{self, Handle},
    keys::{Algorithm, PublicKeyOrCertificate},
};
use settings::{Settings, Strict};
use std::{
    borrow::Cow,
    fmt, io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    net::TcpStream,
    sync::{oneshot, watch},
    time::timeout,
};
use wire::Tap;

/// How long a spare login has. It never asks for a password, so there is nobody to wait for.
const SPARE: Duration = Duration::from_secs(10);
/// How long a server has to answer at all.
const ANSWER: Duration = Duration::from_secs(10);
/// How long it has to open a channel.
const OPEN: Duration = Duration::from_secs(15);
/// How much a server may send on one channel before somebody has read it.
const WINDOW: u32 = 2 << 20;
/// How many servers may stand between us and the one we want.
const DEEP: u32 = 8;

/// A question for the person, in the words that ssh uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub words: String,
    /// It wants a yes or a no.
    pub confirm: bool,
}

/// Shows a question and gives the answer, or nothing when the person does not want to go on. When the future is dropped, nobody waits for the answer any more.
#[derive(Clone)]
pub struct Asker(pub Arc<dyn Fn(Ask) -> Later<'static, Option<String>> + Send + Sync>);

impl fmt::Debug for Asker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Asker")
    }
}

impl Asker {
    async fn secret(&self, words: String) -> Option<String> {
        (self.0)(Ask { words, confirm: false }).await
    }
}

/// Elsewhere this is the folder of the control sockets. Here a login needs no place on the disk.
pub struct Place;
#[derive(Clone)]
pub struct Door;

impl Place {
    pub fn new() -> io::Result<Self> {
        Ok(Self)
    }

    pub fn first(&self) -> Door {
        Door
    }

    pub fn next(&self) -> Door {
        Door
    }

    pub fn remove(&self) {}
}

pub struct Login {
    pub mux: Mux,
}

impl Login {
    /// Logs in. Dropping this future ends the attempt.
    pub async fn make(host: &str, options: &Options, _: Door, spare: bool) -> Result<Self, Fault> {
        let quiet = options.batch || spare;
        let with = With { alive: options.alive_interval, ask: options.ask.clone().filter(|_| !quiet) };
        let limit = if spare { SPARE } else { options.connect_timeout };
        let made = timeout(limit, reach(host.into(), options.args.clone(), with, None, 0)).await;
        Ok(Self { mux: made.map_err(|_| Fault::new(Kind::Timeout, "ssh timed out"))?? })
    }

    /// There is no program to point at.
    pub fn pid(&self) -> Option<u32> {
        None
    }

    pub fn kill(&self) {
        self.mux.close();
    }

    pub fn end(&self) {
        self.mux.close();
    }

    /// Whether this login delivers 32 KB.
    pub async fn delivers(&self) -> bool {
        let done = run(&self.mux, "head -c 32768 /dev/zero", None, base::machine::MOST).await;
        matches!(done, Ok(Output { code: Some(_), .. }))
    }
}

pub(crate) fn down() -> Fault {
    Fault::new(Kind::Down, "SSH connection lost")
}

fn failed(why: impl fmt::Display) -> Fault {
    Fault::new(Kind::Other, format!("ssh could not connect: {why}"))
}

/// The connection that all channels share. Dropping it closes them.
pub struct Mux {
    handle: Arc<Handle<Server>>,
    cut: watch::Sender<bool>,
    gone: watch::Receiver<bool>,
}

impl Mux {
    pub fn closed(&self) -> bool {
        *self.gone.borrow() || *self.cut.borrow()
    }

    /// Resolves when the connection is gone.
    pub fn gone(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut gone = self.gone.clone();
        async move {
            let _ = gone.wait_for(|g| *g).await; // an error means that whoever would tell is gone, and the connection with it
        }
    }

    pub fn close(&self) {
        self.cut.send_replace(true);
    }

    /// Connects to a port as seen from the server.
    pub async fn open(&self, host: &str, port: u16) -> Result<Channel, Fault> {
        let to = host.to_string();
        let made =
            self.channel(format!("{host}:{port}"), move |h| async move { Ok((h.channel_open_direct_tcpip(to, port.into(), "127.0.0.1", 0).await?, None)) });
        Ok(made.await?.channel)
    }

    pub async fn exec(&self, command: impl AsRef<[u8]>) -> Result<Session, Fault> {
        let command = command.as_ref().to_vec();
        self.channel("the command".into(), move |h| async move {
            let channel = h.channel_open_session().await?;
            channel.exec(true, command).await?;
            Ok((channel, Some("the command".into())))
        })
        .await
    }

    /// A service that the server offers by name, such as "sftp".
    pub async fn subsystem(&self, name: &str) -> Result<Session, Fault> {
        let (name, what) = (name.to_string(), format!("its {name} service"));
        self.channel(what.clone(), move |h| async move {
            let channel = h.channel_open_session().await?;
            channel.request_subsystem(true, name).await?;
            Ok((channel, Some(what)))
        })
        .await
    }

    /// The person's own shell on the server, with a terminal of this many columns and rows.
    pub async fn terminal(&self, (cols, rows): (u16, u16)) -> Result<Terminal, Fault> {
        let made = self.channel("a terminal".into(), move |h| async move {
            let channel = h.channel_open_session().await?;
            channel.request_pty(false, "xterm-256color", cols.into(), rows.into(), 0, 0, &[]).await?;
            channel.request_shell(true).await?;
            Ok((channel, Some("a terminal".into())))
        });
        Ok(Terminal(made.await?))
    }

    /// Opens one channel in a task of its own. If nobody waits for it any more, it is closed as soon as it is there, and does not stay open on the server.
    async fn channel<F>(&self, what: String, open: impl FnOnce(Arc<Handle<Server>>) -> F + Send + 'static) -> Result<Session, Fault>
    where
        F: Future<Output = Result<(russh::Channel<client::Msg>, Option<String>), russh::Error>> + Send,
    {
        if self.closed() {
            return Err(down());
        }
        let (handle, (tell, told)) = (self.handle.clone(), oneshot::channel());
        tokio::spawn(async move {
            let made = match open(handle).await {
                Ok((mut channel, asked)) => match asked {
                    Some(what) if !agreed(&mut channel).await => {
                        let _ = channel.close().await;
                        Err(Fault::new(Kind::Refused, format!("the server refused {what}")))
                    }
                    asked => Ok(Session::new(channel, asked.is_some())),
                },
                Err(russh::Error::ChannelOpenFailure(why)) => Err(refused(&why)),
                Err(_) => Err(down()),
            };
            let _ = tell.send(made); // a session that nobody takes ends here
        });
        match timeout(OPEN, told).await {
            Ok(Ok(made)) => made,
            Ok(Err(_)) => Err(down()),
            Err(_) => Err(Fault::new(Kind::Timeout, format!("no answer from {what}"))),
        }
    }
}

impl Drop for Mux {
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether the server does what the channel was opened for.
async fn agreed(channel: &mut russh::Channel<client::Msg>) -> bool {
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return true,
            Some(ChannelMsg::WindowAdjusted { .. }) => {}
            _ => return false,
        }
    }
}

/// SSH's own numbers for the reasons.
fn refused(why: &ChannelOpenFailure) -> Fault {
    let (number, words) = match why {
        ChannelOpenFailure::AdministrativelyProhibited => (1, "open failed: administratively prohibited"),
        ChannelOpenFailure::ConnectFailed => (2, "Connection refused"),
        ChannelOpenFailure::UnknownChannelType => (3, "open failed: unknown channel type"),
        ChannelOpenFailure::ResourceShortage => (4, "open failed: resource shortage"),
        ChannelOpenFailure::Other { code, .. } => (*code, "open failed"),
    };
    Fault::new(Kind::Open(number), words)
}

#[derive(Clone)]
struct With {
    alive: u32,
    ask: Option<Asker>,
}

/// A server on the way gets the config file, but not the options for the one we want. ssh does the same.
fn for_jump(args: &[String]) -> Vec<String> {
    match args.iter().position(|a| a.starts_with("-F")) {
        Some(i) if args[i] == "-F" => args[i..].iter().take(2).cloned().collect(),
        Some(i) => vec![args[i].clone()],
        None => Vec::new(),
    }
}

/// Connects to a server and signs in, through others if the config says so. `before`: the ones to go through, instead of those from the config.
fn reach(host: String, args: Vec<String>, with: With, before: Option<Vec<String>>, deep: u32) -> Later<'static, Result<Mux, Fault>> {
    Box::pin(async move {
        let s = settings::of(&host, &args).await?;
        let jumps = before.unwrap_or_else(|| s.jumps.clone());
        let (wire, at): (Box<dyn Wire>, String) = if let Some((last, before)) = jumps.split_last() {
            if deep >= DEEP {
                return Err(failed("too many servers on the way"));
            }
            let next =
                hosts::destination(last.strip_prefix("ssh://").unwrap_or(last)).ok_or_else(|| failed(format!("\"{last}\" is not a server to go through")))?;
            let before = Some(before.to_vec()).filter(|b| !b.is_empty());
            let way = reach(next, for_jump(&args), with.clone(), before, deep + 1).await?;
            let channel = way.open(&s.host, s.port).await.map_err(|e| failed(format!("{last} could not reach {} port {}: {e}", s.host, s.port)))?;
            (Box::new(wire::Held { wire: channel, _way: way }), String::new())
        } else if let Some(command) = &s.command {
            (wire::command(command, &s, &host).map_err(failed)?, String::new())
        } else {
            let to = dial(&s).await?;
            let at = to.peer_addr().map(|a| format!(" ({})", a.ip())).unwrap_or_default();
            (Box::new(to), at)
        };
        greet(s, wire, &at, with).await
    })
}

async fn dial(s: &Settings) -> Result<TcpStream, Fault> {
    let to = format!("connect to host {} port {}", s.host, s.port);
    let found = tokio::net::lookup_host((s.host.as_str(), s.port)).await.map_err(|e| failed(format!("Could not resolve hostname {}: {e}", s.host)))?;
    let mut why = failed(format!("Could not resolve hostname {}: it has no address", s.host));
    for address in found {
        match timeout(ANSWER, TcpStream::connect(address)).await {
            Ok(Ok(wire)) => {
                let _ = wire.set_nodelay(true);
                return Ok(wire);
            }
            Ok(Err(e)) if e.kind() == io::ErrorKind::ConnectionRefused => why = failed(format!("{to}: Connection refused")),
            Ok(Err(e)) if e.kind() == io::ErrorKind::TimedOut => why = failed(format!("{to}: Operation timed out")),
            Ok(Err(e)) => why = failed(format!("{to}: {e}")),
            Err(_) => why = failed(format!("{to}: Operation timed out")),
        }
    }
    Err(why)
}

/// The kinds of keys that a server may show, those that are known already first.
fn kinds(s: &Settings, name: &str) -> Vec<Algorithm> {
    let usual = russh::Preferred::default().key.into_owned();
    let known = known::kinds(&s.known, name);
    let rsa = |a: &Algorithm| matches!(a, Algorithm::Rsa { .. });
    let is = |a: &Algorithm| known.iter().any(|k| k == a || (rsa(k) && rsa(a)));
    let (mut first, rest): (Vec<_>, Vec<_>) = usual.into_iter().partition(is);
    first.extend(rest);
    first
}

async fn greet(s: Settings, wire: Box<dyn Wire>, at: &str, with: With) -> Result<Mux, Fault> {
    let name = s.alias.clone().unwrap_or_else(|| known::name(&s.host, s.port));
    let preferred = russh::Preferred { key: Cow::Owned(kinds(&s, &name)), ..russh::Preferred::default() };
    let mut config = client::Config::default();
    config.window_size = WINDOW;
    config.keepalive_interval = Some(Duration::from_secs(with.alive.max(1).into()));
    config.keepalive_max = 3;
    config.preferred = preferred;
    let why = Arc::new(Mutex::new(None));
    let shown = format!("{name}{at}");
    let server =
        Server { name, shown, files: s.known.clone(), own: s.own.first().cloned(), strict: s.strict, hide: s.hashed, ask: with.ask.clone(), why: why.clone() };
    let (tap, cut, gone) = Tap::new(wire);
    let made = client::connect_stream(Arc::new(config), tap, server).await;
    let mut handle = made.map_err(|e| {
        let said = held(&why).take();
        failed(said.unwrap_or_else(|| match e {
            russh::Error::HUP | russh::Error::Disconnect | russh::Error::IO(_) => format!("Connection closed by {} port {}", s.host, s.port),
            e => e.to_string(),
        }))
    })?;
    sign::sign_in(&mut handle, &s, with.ask.as_ref()).await.map_err(failed)?;
    Ok(Mux { handle: Arc::new(handle), cut, gone })
}

/// What this side does when the server has something to say. It decides whether the server is the right one, and takes nothing else from it.
pub(crate) struct Server {
    name: String,
    shown: String,
    files: Vec<PathBuf>,
    own: Option<PathBuf>,
    strict: Strict,
    hide: bool,
    ask: Option<Asker>,
    /// Why it was refused.
    why: Arc<Mutex<Option<String>>>,
}

impl Server {
    async fn trusted(&self, key: &PublicKeyOrCertificate) -> Result<(), String> {
        let not = |why: String| Err(format!("{why}Host key verification failed."));
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else { return not("The server showed a certificate that nobody asked for.\n".into()) };
        let (kind, print) = (known::kind(key), known::print(key));
        match known::look(&self.files, &self.name, key) {
            Verdict::Known => return Ok(()),
            Verdict::Revoked(file) => return not(format!("The {kind} key of {} is marked as revoked in {}.\n", self.name, file.display())),
            Verdict::Changed(file) => {
                return not(format!(
                    "WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!\nThe {kind} key sent by the server is {print}, and another one is kept for {} in {}.\n",
                    self.name,
                    file.display()
                ));
            }
            Verdict::New => {}
        }
        match (self.strict, &self.ask) {
            (Strict::New, _) => {}
            (Strict::Ask, Some(ask)) => {
                let words = format!(
                    "The authenticity of host '{}' can't be established.\n{kind} key fingerprint is {print}.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? ",
                    self.shown
                );
                let answer = (ask.0)(Ask { words, confirm: true }).await.unwrap_or_default();
                if !answer.trim().eq_ignore_ascii_case("yes") && answer.trim() != print {
                    return not(String::new());
                }
            }
            _ => return not(format!("No {kind} host key is known for {}.\n", self.name)),
        }
        if let Some(file) = &self.own
            && let Err(e) = known::learn(file, &self.name, key, self.hide)
        {
            eprintln!("The server's key could not be kept in {} ({e}), so it will be asked about again.", file.display());
        }
        Ok(())
    }
}

impl client::Handler for Server {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let trusted = self.trusted(key).await;
        let good = trusted.is_ok();
        *held(&self.why) = trusted.err();
        Ok(good)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_on_the_way_gets_only_the_config_file() {
        let all = |a: &[&str]| for_jump(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(all(&["-o", "Port=7", "-F", "/a", "-v"]), ["-F", "/a"]);
        assert_eq!(all(&["-F/a", "-v"]), ["-F/a"]);
        assert!(all(&["-o", "Port=7"]).is_empty());
    }
}
