//! What an AI tool starts to use the app: this same program with the word `mcp`. It speaks MCP on stdin and stdout, and passes each request to the open browser.
use crate::screens::NAME;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};
use tokio::{
    io::{AsyncWriteExt, WriteHalf},
    sync::oneshot,
    task::JoinSet,
};
use tools::mcp::{About, Answer, Lines, Mcp};

pub const WORD: &str = "mcp";

/// Runs until the AI tool is gone, and gives the exit code. Nothing if this program was started for something else.
pub fn run(sock: impl FnOnce() -> PathBuf) -> Option<i32> {
    if std::env::args().nth(1).as_deref() != Some(WORD) {
        return None;
    }
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return Some(1) };
    rt.block_on(serve(Arc::new(Browser { sock: sock(), line: tokio::sync::Mutex::default() })));
    // Whatever still waits, waits for nobody.
    rt.shutdown_background();
    Some(0)
}

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

struct Line {
    out: WriteHalf<Wire>,
    waiting: Waiting,
    next: u64,
}

struct Browser {
    sock: PathBuf,
    line: tokio::sync::Mutex<Option<Line>>,
}

#[cfg(unix)]
type Wire = tokio::net::UnixStream;
#[cfg(windows)]
type Wire = tokio::net::windows::named_pipe::NamedPipeClient;

#[cfg(unix)]
async fn reach(sock: &Path) -> Option<Wire> {
    Wire::connect(sock).await.ok()
}

/// The file has the name of the pipe. While another program is coming in there, it is busy for a moment.
#[cfg(windows)]
async fn reach(sock: &Path) -> Option<Wire> {
    const BUSY: i32 = 231;
    let name = std::fs::read_to_string(sock).ok()?;
    for _ in 0..40 {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(&name) {
            Err(e) if e.raw_os_error() == Some(BUSY) => tokio::time::sleep(std::time::Duration::from_millis(25)).await,
            wire => return wire.ok(),
        }
    }
    None
}

async fn connect(sock: &Path) -> Option<Line> {
    let (read, out) = tokio::io::split(reach(sock).await?);
    let waiting = Waiting::default();
    let mine = waiting.clone();
    tokio::spawn(async move {
        let mut lines = Lines::new(read);
        while let Ok(Some(text)) = lines.next_line().await {
            let Ok(m) = serde_json::from_str::<Value>(&text) else { break };
            let to = m["id"].as_u64().and_then(|id| mine.lock().unwrap_or_else(PoisonError::into_inner).remove(&id));
            if let Some((to, answer)) = to.zip(serde_json::from_value(m).ok()) {
                let _ = to.send(answer);
            }
        }
        // Whoever still waits now hears that the browser is gone. `next` of a closed line is never used again.
        mine.lock().unwrap_or_else(PoisonError::into_inner).clear();
    });
    Some(Line { out, waiting, next: 1 })
}

impl Browser {
    async fn call(&self, client: String, tool: String, args: Value) -> Answer {
        let answered = {
            let mut line = self.line.lock().await;
            let mut sent = None;
            // A line from before the browser was closed breaks at the first word, and then a new one is tried.
            for _ in 0..2 {
                if line.is_none() {
                    *line = connect(&self.sock).await;
                }
                let Some(l) = line.as_mut() else { break };
                let (id, (tell, told)) = (l.next, oneshot::channel());
                l.next += 1;
                l.waiting.lock().unwrap_or_else(PoisonError::into_inner).insert(id, tell);
                let text = format!("{}\n", json!({ "id": id, "client": client, "tool": tool, "args": args }));
                if l.out.write_all(text.as_bytes()).await.is_ok() {
                    sent = Some((told, l.waiting.clone()));
                    break;
                }
                *line = None;
            }
            sent
        };
        let Some((told, from)) = answered else { return Answer::error(format!("{NAME} is not open. Ask the person to open it, then try again.")) };
        match told.await {
            Ok(answer) => answer,
            Err(_) => {
                // Another call may have made a new line by now.
                self.line.lock().await.take_if(|l| Arc::ptr_eq(&l.waiting, &from));
                Answer::error(format!("{NAME} was closed."))
            }
        }
    }
}

fn say(m: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{m}").and_then(|()| out.flush());
}

async fn serve(browser: Arc<Browser>) {
    let about = About { name: NAME.into(), id: env!("PRODUCT_ID").into(), version: env!("CARGO_PKG_VERSION").into() };
    let mcp = Arc::new(Mcp::new(about, move |client, tool, args| {
        let browser = browser.clone();
        async move { Ok(browser.call(client, tool, args).await) }
    }));
    let (mut lines, mut open) = (Lines::new(tokio::io::stdin()), JoinSet::new());
    while let Ok(Some(text)) = lines.next_line().await {
        let Ok(m) = serde_json::from_str::<Value>(&text) else {
            say(&json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "not JSON" } }));
            continue;
        };
        let mcp = mcp.clone();
        open.spawn(async move {
            if let Some(answer) = mcp.handle(&m).await {
                say(&answer);
            }
        });
        while open.try_join_next().is_some() {}
    }
    while open.join_next().await.is_some() {}
}
