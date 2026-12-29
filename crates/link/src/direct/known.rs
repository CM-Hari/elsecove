//! Which servers are known. It reads the same files as ssh, and decides as ssh does.
use russh::keys::{
    Algorithm, HashAlg, PublicKey,
    ssh_key::known_hosts::{Entry, HostPatterns, KnownHosts, Marker},
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Known,
    /// Another key of the same kind is kept for this server, in this file.
    Changed(PathBuf),
    /// Somebody has marked this very key as stolen.
    Revoked(PathBuf),
    New,
}

/// The name under which a server's key is kept.
pub fn name(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    if port == 22 { host } else { format!("[{host}]:{port}") }
}

fn hashed(salt: &[u8], name: &str) -> [u8; 20] {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, salt);
    let mut out = [0; 20];
    out.copy_from_slice(ring::hmac::sign(&key, name.as_bytes()).as_ref());
    out
}

fn means(patterns: &HostPatterns, name: &str) -> bool {
    match patterns {
        HostPatterns::HashedName { salt, hash } => hashed(salt, name) == *hash,
        HostPatterns::Patterns(all) => {
            let letters: Vec<char> = name.chars().collect();
            let fits = |p: &str| crate::hosts::fits(&letters, &p.to_ascii_lowercase().chars().collect::<Vec<_>>());
            // One pattern with "!" that fits takes the whole line away.
            !all.iter().any(|p| p.strip_prefix('!').is_some_and(fits)) && all.iter().any(|p| !p.starts_with('!') && fits(p))
        }
    }
}

/// Every line about this server. A line that nobody can read is left out, as ssh does.
fn lines(file: &Path, name: &str) -> Vec<Entry> {
    let Ok(text) = fs::read(file) else { return Vec::new() };
    let text = String::from_utf8_lossy(&text);
    text.lines().filter_map(|l| KnownHosts::new(l).next()?.ok()).filter(|e| means(e.host_patterns(), name)).collect()
}

pub fn look(files: &[PathBuf], name: &str, key: &PublicKey) -> Verdict {
    let all: Vec<(&PathBuf, Entry)> = files.iter().flat_map(|f| lines(f, name).into_iter().map(move |e| (f, e))).collect();
    let same = |e: &Entry| e.public_key().key_data() == key.key_data();
    if let Some((file, _)) = all.iter().find(|(_, e)| e.marker() == Some(&Marker::Revoked) && same(e)) {
        return Verdict::Revoked((*file).clone());
    }
    let mut plain = all.iter().filter(|(_, e)| e.marker().is_none());
    if plain.clone().any(|(_, e)| same(e)) {
        return Verdict::Known;
    }
    match plain.find(|(_, e)| e.public_key().algorithm() == key.algorithm()) {
        Some((file, _)) => Verdict::Changed((*file).clone()),
        None => Verdict::New,
    }
}

/// The kinds of keys that are kept for this server. It is asked for these first, or it could show one that nobody has seen.
pub fn kinds(files: &[PathBuf], name: &str) -> Vec<Algorithm> {
    let mut out = Vec::new();
    for entry in files.iter().flat_map(|f| lines(f, name)).filter(|e| e.marker().is_none()) {
        let kind = entry.public_key().algorithm();
        if !out.contains(&kind) {
            out.push(kind);
        }
    }
    out
}

pub fn print(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// What ssh calls a kind of key when it talks to people.
pub fn kind(key: &PublicKey) -> &'static str {
    match key.algorithm() {
        Algorithm::Ed25519 => "ED25519",
        Algorithm::Ecdsa { .. } => "ECDSA",
        Algorithm::Rsa { .. } => "RSA",
        _ => "Unknown",
    }
}

/// Keeps a new server's key.
pub fn learn(file: &Path, name: &str, key: &PublicKey, hide: bool) -> io::Result<()> {
    use base64::{Engine, prelude::BASE64_STANDARD as BASE};
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let name = if hide {
        let salt: [u8; 20] = std::array::from_fn(|_| rand());
        format!("|1|{}|{}", BASE.encode(salt), BASE.encode(hashed(&salt, name)))
    } else {
        name.into()
    };
    let key = PublicKey::new(key.key_data().clone(), "").to_openssh().map_err(io::Error::other)?;
    // Somebody may have left the last line without an end.
    let open = fs::read(file).is_ok_and(|b| b.last().is_some_and(|l| *l != b'\n'));
    let mut to = fs::OpenOptions::new().create(true).append(true).open(file)?;
    to.write_all(format!("{}{name} {}\n", if open { "\n" } else { "" }, key.trim()).as_bytes())
}

fn rand() -> u8 {
    let mut one = [0];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut one);
    one[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::parse_public_key_base64;

    const ONE: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
    const TWO: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G1sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X";

    fn file(tag: &str, text: &str) -> Vec<PathBuf> {
        let path = std::env::temp_dir().join(format!("known-{}-{tag}", std::process::id()));
        fs::write(&path, text).unwrap();
        vec![path]
    }

    #[test]
    fn it_decides_as_ssh_does() {
        let (one, two) = (parse_public_key_base64(ONE).unwrap(), parse_public_key_base64(TWO).unwrap());
        let all = file(
            "a",
            &format!(
                "# a comment\nshop,10.0.0.4 ssh-ed25519 {ONE}\n[shop]:2222 ssh-ed25519 {TWO}\n*.lab,!bad.lab ssh-ed25519 {ONE}\nnonsense\n@revoked * ssh-ed25519 {TWO}\n\
                 @cert-authority *.org ssh-ed25519 {ONE}\n"
            ),
        );
        assert_eq!(look(&all, "shop", &one), Verdict::Known);
        assert_eq!(look(&all, "10.0.0.4", &one), Verdict::Known);
        assert_eq!(look(&all, &name("SHOP", 22), &one), Verdict::Known);
        assert_eq!(look(&all, &name("shop", 2222), &one), Verdict::Changed(all[0].clone()));
        assert_eq!(look(&all, &name("shop", 2222), &two), Verdict::Revoked(all[0].clone()), "a stolen key is refused, also where it is known");
        assert_eq!((look(&all, "a.lab", &one), look(&all, "bad.lab", &one)), (Verdict::Known, Verdict::New));
        assert_eq!(look(&all, "x.org", &one), Verdict::New, "an authority's key is not a server's key");
        assert_eq!(look(&[PathBuf::from("/nowhere/at/all")], "shop", &one), Verdict::New);
        assert_eq!((kinds(&all, "shop"), kinds(&all, "new")), (vec![Algorithm::Ed25519], vec![]));
        fs::remove_file(&all[0]).unwrap();
    }

    #[test]
    fn a_new_server_is_known_afterwards() {
        let (one, two) = (parse_public_key_base64(ONE).unwrap(), parse_public_key_base64(TWO).unwrap());
        for hide in [false, true] {
            let all = file(if hide { "b" } else { "c" }, "other ssh-ed25519 broken");
            learn(&all[0], "shop", &one, hide).unwrap();
            assert_eq!((look(&all, "shop", &one), look(&all, "shop", &two)), (Verdict::Known, Verdict::Changed(all[0].clone())));
            assert_eq!(look(&all, "shop2", &one), Verdict::New);
            assert_eq!(fs::read_to_string(&all[0]).unwrap().contains("shop"), !hide);
            fs::remove_file(&all[0]).unwrap();
        }
    }
}
