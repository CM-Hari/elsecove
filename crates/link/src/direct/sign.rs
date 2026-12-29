//! Signing in, in the order that ssh does it: the keys that an agent has, the key files, then what the person types.
use super::{Asker, Server, settings::Settings};
use russh::{
    AgentAuthError, MethodKind, MethodSet, SendError, Signer,
    client::{AuthResult, Handle, KeyboardInteractiveAuthResponse as Reply},
    keys::{
        Algorithm, Certificate, HashAlg, PrivateKey, PublicKey,
        agent::{AgentIdentity, client::AgentClient},
        decode_secret_key,
        signature::Signer as _,
        ssh_encoding::Encode,
        ssh_key::{Signature, private::KeypairData},
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{fs, time::timeout};

/// How often a person may try a password or a passphrase.
const TRIES: usize = 3;
/// How often a server may want one more way to sign in.
const STEPS: usize = 6;
/// An agent that does not answer must not hold up the login for long. Signing may take longer, because some ask the person first.
const AGENT: Duration = Duration::from_secs(5);

type Agent = AgentClient<Box<dyn russh::keys::agent::client::AgentStream + Send + Unpin>>;

enum Went {
    In,
    /// This way did not work.
    No,
    /// It worked, but the server wants another one as well.
    More(MethodSet),
}

fn went(result: AuthResult) -> Went {
    match result {
        AuthResult::Success => Went::In,
        AuthResult::Failure { remaining_methods, partial_success: true } => Went::More(remaining_methods),
        AuthResult::Failure { .. } => Went::No,
    }
}

struct Entry<'a> {
    handle: &'a mut Handle<Server>,
    s: &'a Settings,
    ask: Option<&'a Asker>,
    /// Keys that were tried already.
    used: Vec<PublicKey>,
    hash: Option<HashAlg>,
}

pub async fn sign_in(handle: &mut Handle<Server>, s: &Settings, ask: Option<&Asker>) -> Result<(), String> {
    let lost = |handle: &Handle<Server>| handle.is_closed().then(|| format!("Connection closed by {} port {}", s.host, s.port));
    let mut offered = match handle.authenticate_none(&s.user).await {
        Ok(AuthResult::Success) => return Ok(()),
        Ok(AuthResult::Failure { remaining_methods, .. }) => remaining_methods,
        Err(e) => return Err(lost(handle).unwrap_or_else(|| e.to_string())),
    };
    // A server that says nothing about RSA is taken to know the usual way.
    let hash = handle.best_supported_rsa_hash().await.ok().flatten().unwrap_or(Some(HashAlg::Sha256));
    let mut entry = Entry { handle, s, ask, used: Vec::new(), hash };
    for _ in 0..STEPS {
        let mut more = None;
        for way in &s.ways {
            let went = match way.as_str() {
                "publickey" if offered.contains(&MethodKind::PublicKey) => entry.keys().await,
                "keyboard-interactive" if offered.contains(&MethodKind::KeyboardInteractive) => entry.questions().await,
                "password" if offered.contains(&MethodKind::Password) => entry.password().await,
                _ => continue,
            };
            match went? {
                Went::In => return Ok(()),
                Went::More(methods) => {
                    more = Some(methods);
                    break;
                }
                Went::No => {}
            }
            if let Some(why) = lost(entry.handle) {
                return Err(why);
            }
        }
        match more {
            Some(methods) => offered = methods,
            None => break,
        }
    }
    let ways: Vec<String> = offered.iter().map(String::from).collect();
    Err(format!("{}@{}: Permission denied ({}).", s.user, s.host, ways.join(",")))
}

impl Entry<'_> {
    fn denied(&self) -> String {
        format!("{}@{}: Permission denied.", self.s.user, self.s.host)
    }

    async fn keys(&mut self) -> Result<Went, String> {
        let mut files = Vec::new();
        for path in &self.s.keys {
            files.extend(File::read(path).await);
        }
        if let Some(mut agent) = agent(self.s.agent.as_deref()).await {
            let mut all = timeout(AGENT, agent.request_identities()).await.ok().and_then(Result::ok).unwrap_or_default();
            let place = |i: &AgentIdentity| files.iter().position(|f| f.public.as_ref().is_some_and(|p| p.key_data() == i.public_key().key_data()));
            if self.s.only {
                all.retain(|i| place(i).is_some());
            }
            all.sort_by_key(|i| place(i).unwrap_or(usize::MAX)); // the ones from the config come first
            for identity in all {
                match self.offer(&identity, &mut agent).await {
                    Went::No => {}
                    went => return Ok(went),
                }
            }
        }
        for file in files {
            match self.file(file).await {
                Went::No => {}
                went => return Ok(went),
            }
        }
        Ok(Went::No)
    }

    /// Shows the server a key. Only if it takes that key, the signer has to sign.
    async fn offer<S: Signer>(&mut self, identity: &AgentIdentity, signer: &mut S) -> Went {
        let user = self.s.user.clone();
        let rsa = self.hash;
        let hash = |a: &Algorithm| if matches!(a, Algorithm::Rsa { .. }) { rsa } else { None };
        let done = match identity {
            AgentIdentity::PublicKey { key, .. } => {
                if self.used.iter().any(|k| k.key_data() == key.key_data()) {
                    return Went::No;
                }
                self.used.push(key.clone());
                self.handle.authenticate_publickey_with(user, key.clone(), hash(&key.algorithm()), signer).await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                self.handle.authenticate_certificate_with(user, certificate.clone(), hash(&certificate.algorithm()), signer).await
            }
        };
        done.map_or(Went::No, went) // a signer that cannot sign is one key less
    }

    async fn file(&mut self, mut file: File) -> Went {
        let mut signer = FileSigner { path: file.path.clone(), ask: self.ask.cloned(), key: None };
        if file.public.is_none() {
            // Some old kinds of files do not tell their public half while they are locked.
            match signer.key().await {
                Some(key) => file.public = Some(key.public_key().clone()),
                None => return Went::No,
            }
        }
        if let Some(certificate) = file.certificate {
            match self.offer(&AgentIdentity::Certificate { certificate, comment: String::new() }, &mut signer).await {
                Went::No => {}
                went => return went,
            }
        }
        match file.public {
            Some(key) => self.offer(&AgentIdentity::PublicKey { key, comment: String::new() }, &mut signer).await,
            None => Went::No,
        }
    }

    /// The server asks, with words of its own. This is also how one-time codes work.
    async fn questions(&mut self) -> Result<Went, String> {
        let Some(ask) = self.ask else { return Ok(Went::No) };
        let who = format!("({}@{}) ", self.s.user, self.s.host);
        for _ in 0..TRIES {
            let mut reply = self.handle.authenticate_keyboard_interactive_start(&self.s.user, None).await.map_err(|e| e.to_string())?;
            let mut asked = false;
            loop {
                match reply {
                    Reply::Success => return Ok(Went::In),
                    Reply::Failure { remaining_methods, partial_success: true } => return Ok(Went::More(remaining_methods)),
                    Reply::Failure { .. } => break,
                    Reply::InfoRequest { name, instructions, prompts } => {
                        let mut answers = Vec::new();
                        for prompt in prompts {
                            asked = true;
                            let before: Vec<&str> = [name.trim(), instructions.trim()].into_iter().filter(|t| !t.is_empty() && answers.is_empty()).collect();
                            let words =
                                [before.join("\n"), format!("{who}{}", prompt.prompt)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
                            answers.push(ask.secret(words).await.ok_or_else(|| self.denied())?);
                        }
                        reply = self.handle.authenticate_keyboard_interactive_respond(answers).await.map_err(|e| e.to_string())?;
                    }
                }
            }
            if !asked {
                break; // it says no without a question, and would do so again
            }
        }
        Ok(Went::No)
    }

    async fn password(&mut self) -> Result<Went, String> {
        let Some(ask) = self.ask else { return Ok(Went::No) };
        for _ in 0..TRIES {
            let typed = ask.secret(format!("{}@{}'s password: ", self.s.user, self.s.host)).await.ok_or_else(|| self.denied())?;
            match went(self.handle.authenticate_password(&self.s.user, typed).await.map_err(|e| e.to_string())?) {
                Went::No if !self.handle.is_closed() => {}
                went => return Ok(went),
            }
        }
        Ok(Went::No)
    }
}

/// A key file, as far as it can be read without unlocking it.
struct File {
    path: PathBuf,
    public: Option<PublicKey>,
    certificate: Option<Certificate>,
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

impl File {
    async fn read(path: &Path) -> Option<Self> {
        let secret = fs::read_to_string(path).await.ok()?;
        let public = fs::read_to_string(beside(path, ".pub")).await.ok().and_then(|t| PublicKey::from_openssh(t.trim()).ok());
        let public = public.or_else(|| PrivateKey::from_openssh(&secret).ok().map(|k| k.public_key().clone()));
        let certificate = fs::read_to_string(beside(path, "-cert.pub")).await.ok().and_then(|t| Certificate::from_openssh(t.trim()).ok());
        Some(Self { path: path.into(), public, certificate })
    }
}

/// Signs with a key file. It is unlocked only once the server has said that it takes this key.
struct FileSigner {
    path: PathBuf,
    ask: Option<Asker>,
    key: Option<Arc<PrivateKey>>,
}

impl FileSigner {
    async fn key(&mut self) -> Option<Arc<PrivateKey>> {
        if self.key.is_none() {
            self.key = self.unlock().await.map(Arc::new);
        }
        self.key.clone()
    }

    async fn unlock(&self) -> Option<PrivateKey> {
        let secret = fs::read_to_string(&self.path).await.ok()?;
        match decode_secret_key(&secret, None) {
            Ok(key) if !key.is_encrypted() => return Some(key),
            Ok(_) | Err(russh::keys::Error::KeyIsEncrypted) => {}
            Err(_) => return None,
        }
        let ask = self.ask.as_ref()?;
        for _ in 0..TRIES {
            let typed = ask.secret(format!("Enter passphrase for key '{}': ", self.path.display())).await?;
            // This takes a good part of a second on purpose, so that nobody can guess quickly.
            let text = secret.clone();
            if let Ok(Ok(key)) = tokio::task::spawn_blocking(move || decode_secret_key(&text, Some(&typed))).await {
                return Some(key);
            }
        }
        None
    }
}

fn signed(key: &PrivateKey, hash: Option<HashAlg>, data: &[u8]) -> Option<Vec<u8>> {
    let signature: Signature = match key.key_data() {
        KeypairData::Rsa(rsa) => (rsa, hash).try_sign(data).ok()?,
        other => other.try_sign(data).ok()?,
    };
    let mut out = Vec::new();
    signature.encode_prefixed(&mut out).ok()?;
    Some(out)
}

impl Signer for FileSigner {
    type Error = AgentAuthError;

    async fn auth_sign(&mut self, _: &AgentIdentity, hash: Option<HashAlg>, mut data: Vec<u8>) -> Result<Vec<u8>, Self::Error> {
        let not = || AgentAuthError::Send(SendError {});
        let key = self.key().await.ok_or_else(not)?;
        let signature = signed(&key, hash, &data).ok_or_else(not)?;
        data.extend(signature);
        Ok(data)
    }
}

/// The agent that the config names, or the usual one. An agent keeps unlocked keys, and signs without giving them away.
async fn agent(named: Option<&str>) -> Option<Agent> {
    let from = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let at = match named {
        Some("none") => return None,
        Some("SSH_AUTH_SOCK") | None => from("SSH_AUTH_SOCK"),
        Some(name) if name.starts_with('$') => from(name.trim_start_matches('$').trim_matches(['{', '}'])),
        Some(path) => Some(path.into()),
    };
    timeout(AGENT, connect(at)).await.ok().flatten()
}

#[cfg(unix)]
async fn connect(at: Option<String>) -> Option<Agent> {
    Some(AgentClient::connect_uds(at?).await.ok()?.dynamic())
}

/// Windows' own agent listens on a pipe with this name.
#[cfg(windows)]
async fn connect(at: Option<String>) -> Option<Agent> {
    let at = at.unwrap_or_else(|| r"\\.\pipe\openssh-ssh-agent".into()).replace('/', "\\");
    if !at.starts_with(r"\\.\pipe\") {
        return None;
    }
    Some(AgentClient::connect_named_pipe(at).await.ok()?.dynamic())
}
