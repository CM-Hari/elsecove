//! ssh asks its questions (password, passphrase, code, new host key) through a small helper program. The helper is this same program, started again by ssh with two words
//! in its environment.
use super::raise;
use crate::{app::on_app, private::word};
use engine::on_main;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    os::unix::{fs::DirBuilderExt, net::UnixStream},
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixListener,
};

const SOCK: &str = "OWN_ASK_SOCK";
const KEY: &str = "OWN_ASK_KEY";

/// When ssh started this program: passes the question on, prints the answer, and gives the exit code. Otherwise nothing.
pub fn helper() -> Option<i32> {
    let (sock, key) = (std::env::var_os(SOCK)?, std::env::var(KEY).ok()?);
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let ask = move || -> Option<String> {
        let mut line = UnixStream::connect(sock).ok()?;
        writeln!(line, "{}", json!({ "key": key, "prompt": prompt, "hint": std::env::var("SSH_ASKPASS_PROMPT").ok() })).ok()?;
        let mut answer = String::new();
        line.read_to_string(&mut answer).ok()?;
        serde_json::from_str::<Value>(&answer).ok()?["answer"].as_str().map(Into::into)
    };
    match ask() {
        Some(answer) => {
            println!("{answer}");
            Some(0)
        }
        None => Some(1),
    }
}

/// Listens for the helper. Only this user can reach the socket, and only an ssh that this app started knows a key.
pub struct Desk {
    folder: PathBuf,
    servers: Arc<Mutex<HashMap<String, String>>>,
}

impl Desk {
    pub fn open() -> std::io::Result<Self> {
        let folder = std::env::temp_dir().join(format!("ask-{}", word()));
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        let listener = UnixListener::bind(folder.join("s"))?;
        let servers: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let known = servers.clone();
        tokio::spawn(async move {
            while let Ok((line, _)) = listener.accept().await {
                tokio::spawn(serve(line, known.clone()));
            }
        });
        Ok(Self { folder, servers })
    }

    /// What ssh needs in its environment to ask about this server.
    pub fn env(&self, server: &str) -> Vec<(String, String)> {
        let key = word();
        if let Ok(mut servers) = self.servers.lock() {
            servers.insert(key.clone(), server.into());
        }
        let me = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        let sock = self.folder.join("s").to_string_lossy().into_owned();
        [("SSH_ASKPASS", me), ("SSH_ASKPASS_REQUIRE", "force".into()), ("DISPLAY", display), (SOCK, sock), (KEY, key)].map(|(k, v)| (k.to_string(), v)).into()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

async fn serve(mut line: tokio::net::UnixStream, known: Arc<Mutex<HashMap<String, String>>>) {
    let (read, mut write) = line.split();
    let mut read = BufReader::new(read.take(100_000));
    let mut text = String::new();
    if read.read_line(&mut text).await.is_err() {
        return;
    }
    let Ok(q) = serde_json::from_str::<Value>(&text) else { return };
    let Some(server) = q["key"].as_str().and_then(|k| known.lock().ok()?.get(k).cloned()) else { return };
    let prompt: String = q["prompt"].as_str().unwrap_or_default().chars().take(2000).collect();
    let confirm = q["hint"] == "confirm" || prompt.contains("(yes/no");
    let (id, answered) = raise(server, prompt, confirm, q["hint"] == "none");
    let mut rest = [0; 1];
    let reply = tokio::select! {
        reply = answered => reply.unwrap_or_default(),
        // ssh gave up, so nobody waits for the answer any more.
        _ = read.read(&mut rest) => return on_main(move |_| on_app(|a| a.answer(id, None))),
    };
    let _ = write.write_all(format!("{}\n", json!({ "answer": reply })).as_bytes()).await;
}
