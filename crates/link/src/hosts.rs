//! Servers from the person's own ssh config. Only Host, Include, HostName, User and Port lines are read. Keys are never opened.
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// How deep one file may include another.
const DEEP: u32 = 5;

/// The ssh config of one person, by their home folder.
pub struct Config {
    home: PathBuf,
}

#[derive(Default)]
struct Host {
    name: String,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { home: std::env::home_dir().unwrap_or_default() }
    }
}

impl Config {
    pub fn of(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    /// The names of all servers, in the order of the file.
    pub fn names(&self) -> Vec<String> {
        self.addresses().into_iter().map(|(name, _)| name).collect()
    }

    /// Each name with its "user@address", for the server list. The address is empty when the config says nothing about it.
    /// Code hosts such as GitHub use the login "git" and have nothing to browse, so they have none.
    pub fn addresses(&self) -> Vec<(String, Option<String>)> {
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        for host in self.read(&self.home.join(".ssh/config"), 0) {
            if !out.iter().any(|(name, _)| *name == host.name) {
                let address = host.address();
                out.push((host.name, address));
            }
        }
        out
    }

    fn read(&self, file: &Path, depth: u32) -> Vec<Host> {
        let Ok(bytes) = fs::read(file) else { return Vec::new() };
        let mut out: Vec<Host> = Vec::new();
        let mut block = 0..0; // the hosts that the lines below belong to
        for line in String::from_utf8_lossy(&bytes).split('\n') {
            let Some((what, words)) = parse(line) else { continue };
            match what.as_str() {
                "match" => block = 0..0,
                "host" => {
                    let from = out.len();
                    out.extend(words.into_iter().filter(|w| !w.contains(['*', '?', '!'])).map(|name| Host { name, ..Host::default() }));
                    block = from..out.len();
                }
                "include" if depth < DEEP => {
                    for file in words.iter().flat_map(|w| self.files(w)) {
                        out.extend(self.read(&file, depth + 1));
                    }
                }
                "include" => {}
                what => {
                    for host in &mut out[block.clone()] {
                        let value = match what {
                            "hostname" => &mut host.hostname,
                            "user" => &mut host.user,
                            _ => &mut host.port,
                        };
                        if value.is_none() {
                            *value = words.first().cloned(); // ssh uses the first value it finds
                        }
                    }
                }
            }
        }
        out
    }

    /// The files that an Include means. Its last part may have * and ? in it.
    fn files(&self, word: &str) -> Vec<PathBuf> {
        let word = match word.strip_prefix('~') {
            Some(rest) => format!("{}{rest}", self.home.display()),
            None => word.into(),
        };
        let path = tidy(&self.home.join(".ssh").join(word));
        let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return vec![path] };
        if !name.contains(['*', '?']) {
            return vec![path];
        }
        let pattern: Vec<char> = name.chars().collect();
        let all = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
        let mut names: Vec<String> = all.filter(|n| fits(&n.chars().collect::<Vec<_>>(), &pattern)).collect();
        names.sort();
        names.into_iter().map(|n| folder.join(n)).collect()
    }
}

impl Host {
    fn address(&self) -> Option<String> {
        let given = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
        let (user, port) = (given(&self.user), given(&self.port).filter(|p| p != "22"));
        if user.as_deref() == Some("git") {
            return None;
        }
        if user.is_none() && given(&self.hostname).is_none() {
            return Some(String::new());
        }
        let user = user.map(|u| u + "@").unwrap_or_default();
        let port = port.map(|p| format!(":{p}")).unwrap_or_default();
        Some(format!("{user}{}{port}", self.hostname.as_ref().unwrap_or(&self.name)))
    }
}

fn blank(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// One line as its keyword in small letters and the words after it.
fn parse(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim_matches(blank);
    let (key, rest) = line.split_at(line.find(|c: char| !c.is_ascii_alphabetic())?);
    let key = key.to_ascii_lowercase();
    if !["host", "include", "match", "hostname", "user", "port"].contains(&key.as_str()) || !rest.starts_with(|c| blank(c) || c == '=') {
        return None;
    }
    let rest = rest.trim_start_matches(blank);
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start_matches(blank);
    if rest.is_empty() || rest.contains(['\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    Some((key, words(rest)))
}

/// Words stand between spaces, or between quote marks when they have spaces in them.
fn words(mut rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        rest = rest.trim_start_matches(blank);
        if rest.is_empty() {
            return out;
        }
        let quoted = rest.strip_prefix('"').and_then(|r| r.find('"')).filter(|n| *n > 0).map(|n| n + 2);
        let (word, more) = rest.split_at(quoted.or_else(|| rest.find(blank)).unwrap_or(rest.len()));
        let word = word.strip_prefix('"').unwrap_or(word);
        out.push(word.strip_suffix('"').unwrap_or(word).into());
        rest = more;
    }
}

/// Takes "." and ".." out of a path without looking at the disk.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

/// Whether a name fits a pattern: * stands for anything and ? for one character. It goes back to the last * only, so no pattern can make it slow.
pub(crate) fn fits(name: &[char], pattern: &[char]) -> bool {
    let (mut n, mut p, mut star) = (0, 0, None);
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((n, p));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            (n, p) = (n + 1, p + 1);
        } else if let Some((from, at)) = star {
            star = Some((from + 1, at));
            (n, p) = (from + 1, at + 1);
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// What a person may type: a config name, host, user@host, or any of these with :port. Returns what to hand to ssh, if it is one of those.
pub fn destination(text: &str) -> Option<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (user, place) = match text.trim_matches(blank).split_once('@') {
        Some((user, place)) => (Some(user), place),
        None => (None, text.trim_matches(blank)),
    };
    if user.is_some_and(|u| u.is_empty() || u.starts_with('-') || !u.chars().all(|c| word(c) || ".+-".contains(c))) {
        return None;
    }
    let split = if place.starts_with('[') { place.find(']')? + 1 } else { place.find(':').unwrap_or(place.len()) };
    let (host, port) = place.split_at(split);
    let good = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(six) => !six.is_empty() && six.chars().all(|c| c.is_ascii_hexdigit() || c == ':'),
        None => host.starts_with(word) && host.ends_with(word) && host.chars().all(|c| word(c) || ".-".contains(c)),
    };
    let user = user.map(|u| format!("{u}@")).unwrap_or_default();
    if !good {
        None
    } else if port.is_empty() {
        Some(format!("{user}{host}"))
    } else {
        let digits = port.strip_prefix(':').filter(|d| (1..=5).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))?;
        Some(format!("ssh://{user}{host}:{digits}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two things that the original gets wrong, so they are not among what it is compared with.
    #[test]
    fn an_equals_sign_between_spaces_and_a_word_without_a_value() {
        assert_eq!(parse("Host = shop"), Some(("host".into(), vec!["shop".into()]))); // the original finds a server named "="
        assert_eq!(parse("HostName =10.0.0.4 "), Some(("hostname".into(), vec!["10.0.0.4".into()])));
        assert_eq!(parse("Host   "), None); // the original fails, and shows no servers at all
        assert_eq!(parse("Host ="), None);
    }

    #[test]
    fn a_pattern_cannot_make_it_slow() {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(!fits(&chars(&"a".repeat(5000)), &chars(&("*a".repeat(500) + "b"))));
        assert!(fits(&chars("site.conf"), &chars("*.c?nf")) && !fits(&chars("site"), &chars("site?")));
    }
}
