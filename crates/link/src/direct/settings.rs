//! What the person's ssh config says about a server. The system's ssh reads the config (`ssh -G`), so every rule in it counts as it always does.
use base::machine::{Fault, Kind};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The name that the server's key is kept under, if it is not the address.
    pub alias: Option<String>,
    pub keys: Vec<PathBuf>,
    /// Use only the keys above, and none that an agent has besides them.
    pub only: bool,
    /// Where the agent listens. `none` switches it off.
    pub agent: Option<String>,
    pub known: Vec<PathBuf>,
    /// The part of `known` that belongs to the person, where new servers are added.
    pub own: Vec<PathBuf>,
    pub strict: Strict,
    pub hashed: bool,
    /// Other servers to go through, first one first.
    pub jumps: Vec<String>,
    /// A program that makes the connection.
    pub command: Option<String>,
    /// The ways to sign in, best one first.
    pub ways: Vec<String>,
}

/// What to do with a server that nobody has seen before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Strict {
    #[default]
    Ask,
    /// Only servers that are known already.
    Yes,
    /// New ones are taken without a question. Changed ones never are.
    New,
}

const WAYS: [&str; 3] = ["publickey", "keyboard-interactive", "password"];

/// Paths stand there as they do in the config, and "~" is the home folder.
fn path(word: &str) -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_default();
    match word.strip_prefix('~').and_then(|r| r.strip_prefix(['/', '\\'])) {
        Some(rest) => home().join(rest),
        None => word.replace("%d", &home().to_string_lossy()).into(),
    }
}

/// Several paths stand between spaces. One with a space in it has quote marks around it, or it is one of Windows' own folders, which ssh writes without them.
fn paths(value: &str) -> Vec<PathBuf> {
    let mut out: Vec<String> = Vec::new();
    let mut quoted = false;
    let mut fresh = true;
    for c in value.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => fresh = true,
            c => {
                if std::mem::take(&mut fresh) {
                    out.push(String::new());
                }
                if let Some(last) = out.last_mut() {
                    last.push(c);
                }
            }
        }
    }
    out.iter().filter(|w| *w != "none").map(|w| path(w)).collect()
}

/// The lines of `ssh -G`: a word in small letters, and its value.
pub fn read(text: &str) -> Settings {
    let mut s = Settings { port: 22, ways: WAYS.map(String::from).into(), ..Settings::default() };
    let mut off: Vec<&str> = Vec::new();
    for line in text.lines() {
        let Some((what, value)) = line.trim_end().split_once(' ') else { continue };
        let some = || Some(value.to_string()).filter(|v| !v.is_empty() && v != "none");
        match what {
            "hostname" => s.host = value.into(),
            "port" => s.port = value.parse().unwrap_or(22),
            "user" => s.user = value.into(),
            "hostkeyalias" => s.alias = some(),
            "identityfile" => s.keys.push(path(value.trim_matches('"'))),
            "identitiesonly" => s.only = value == "yes",
            "identityagent" => s.agent = Some(value.into()),
            "userknownhostsfile" => {
                s.own = paths(value);
                s.known.splice(0..0, s.own.clone());
            }
            "globalknownhostsfile" => s.known.extend(paths(value)),
            "stricthostkeychecking" => {
                s.strict = match value {
                    "yes" | "true" => Strict::Yes,
                    "accept-new" | "no" | "off" | "false" => Strict::New,
                    _ => Strict::Ask,
                }
            }
            "hashknownhosts" => s.hashed = value == "yes",
            "proxyjump" => s.jumps = some().map(|v| v.split(',').map(|j| j.trim().to_string()).collect()).unwrap_or_default(),
            "proxycommand" => s.command = some(),
            "preferredauthentications" => s.ways = value.split(',').map(String::from).collect(),
            "pubkeyauthentication" if matches!(value, "no" | "false") => off.push("publickey"),
            "passwordauthentication" if matches!(value, "no" | "false") => off.push("password"),
            "kbdinteractiveauthentication" if matches!(value, "no" | "false") => off.push("keyboard-interactive"),
            _ => {}
        }
    }
    s.ways.retain(|w| WAYS.contains(&w.as_str()) && !off.contains(&w.as_str()));
    s
}

/// Asks the system's ssh. It only reads files for this, and connects to nothing.
pub async fn of(host: &str, args: &[String]) -> Result<Settings, Fault> {
    let broken = |why: &str| Fault::new(Kind::Other, format!("ssh could not connect: {why}"));
    let mut ssh = Command::new("ssh");
    ssh.args(args).args(["-G", "--", host]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    crate::program::quiet(&mut ssh);
    let done = timeout(Duration::from_secs(10), ssh.output()).await.map_err(|_| broken("reading its config took too long"))?;
    let done = done.map_err(|e| broken(&format!("the ssh program did not start ({e})")))?;
    if !done.status.success() {
        return Err(broken(String::from_utf8_lossy(&done.stderr).trim()));
    }
    let s = read(&String::from_utf8_lossy(&done.stdout));
    if s.host.is_empty() || s.user.is_empty() { Err(broken("its config names no server")) } else { Ok(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ssh_says_is_understood() {
        let s = read(
            "user ann\nhostname 10.0.0.4\nport 2222\nstricthostkeychecking ask\nidentitiesonly yes\nidentityfile ~/.ssh/one\nidentityfile C:\\keys\\two\nproxyjump a@b:7,c\n\
             proxycommand none\nuserknownhostsfile ~/.ssh/known_hosts \"C:\\my files\\known\"\nglobalknownhostsfile /etc/ssh/known\npasswordauthentication no\nhashknownhosts yes",
        );
        assert_eq!((s.user.as_str(), s.host.as_str(), s.port, s.only, s.hashed, s.strict), ("ann", "10.0.0.4", 2222, true, true, Strict::Ask));
        assert_eq!((s.keys.len(), s.own.len(), s.known.len(), s.jumps.len(), s.command), (2, 2, 3, 2, None));
        assert!(s.keys[0].is_absolute() && s.known[1].ends_with("C:\\my files\\known") && s.known[2].ends_with("known"));
        assert_eq!(s.ways, ["publickey", "keyboard-interactive"]);
    }

    #[test]
    fn a_changed_key_is_never_taken_by_a_setting() {
        assert_eq!(read("stricthostkeychecking no").strict, Strict::New);
        assert_eq!(read("stricthostkeychecking true").strict, Strict::Yes);
    }
}
