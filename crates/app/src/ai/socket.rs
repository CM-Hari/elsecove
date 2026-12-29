//! Other programs on this computer reach the browser through a private socket. Each one needs your OK first.
use super::run::{Caller, call};
use crate::{history::cut, reach::on};
use serde_json::{Value, json};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, watch},
};
use tools::{
    mcp::{Answer, Lines},
    redact::tidy,
    tools::{tool, wrong},
};

/// Calls one tool may have waiting.
const MOST: u32 = 20;
/// No request of a tool is anywhere near as long.
const LONGEST: usize = 8 << 20;

/// Makes the socket, private from the first moment and not a moment later: it gets its name only once nobody else can use it.
#[cfg(unix)]
pub fn listen(at: &Path) -> io::Result<()> {
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    };
    use tokio::net::UnixListener;
    let making = at.with_extension("new");
    let _ = fs::remove_dir_all(&making);
    fs::DirBuilder::new().mode(0o700).create(&making)?;
    let first = making.join("s");
    let made = UnixListener::bind(&first).and_then(|l| {
        fs::set_permissions(&first, fs::Permissions::from_mode(0o600))?;
        fs::rename(&first, at)?;
        Ok((l, fs::metadata(at)?.uid()))
    });
    let _ = fs::remove_dir_all(&making);
    let (listener, me) = made?;
    crate::server::WORK.spawn(async move {
        while let Ok((line, _)) = listener.accept().await {
            // The rights on the file say the same. This holds even if someone changes them.
            if line.peer_cred().is_ok_and(|c| c.uid() == me) {
                tokio::spawn(serve(line));
            }
        }
    });
    Ok(())
}

/// On Windows it is a pipe that only your account can use. Any program could make one with a name that is known, so the name is a new one each time,
/// and the file in your folder tells it.
#[cfg(windows)]
pub fn listen(at: &Path) -> io::Result<()> {
    use crate::private;
    let name = format!(r"\\.\pipe\{}-{}", env!("PRODUCT_ID"), private::word());
    let mut next = engine::private_pipe(&name, true)?;
    let _ = std::fs::remove_file(at);
    io::Write::write_all(&mut private::create(at)?, name.as_bytes())?;
    crate::server::WORK.spawn(async move {
        while next.connect().await.is_ok() {
            // The next program needs an end of its own to come to.
            let Ok(new) = engine::private_pipe(&name, false) else { return };
            tokio::spawn(serve(std::mem::replace(&mut next, new)));
        }
    });
    Ok(())
}

struct Request {
    id: Value,
    who: String,
    tool: String,
    args: Value,
}

struct Client {
    id: u32,
    /// True once the program is gone or was cut off.
    gone: AtomicBool,
    waiting: AtomicU32,
    out: mpsc::UnboundedSender<String>,
}

impl Client {
    fn send(&self, id: &Value, answer: &Answer) {
        let mut m = json!({ "id": id });
        if let (Some(m), Ok(Value::Object(a))) = (m.as_object_mut(), serde_json::to_value(answer)) {
            m.extend(a);
        }
        let _ = self.out.send(format!("{m}\n"));
    }
}

static NEXT: AtomicU32 = AtomicU32::new(1);

async fn serve(line: impl AsyncRead + AsyncWrite + Send + 'static) {
    let (read, mut write) = tokio::io::split(line);
    let (out, mut lines_out) = mpsc::unbounded_channel::<String>();
    let me = Arc::new(Client { id: NEXT.fetch_add(1, Relaxed), gone: AtomicBool::new(false), waiting: AtomicU32::new(0), out });
    let (close, mut closed) = watch::channel(false);
    let mut stop = closed.clone();
    let writer = tokio::spawn(async move {
        loop {
            let text = tokio::select! { text = lines_out.recv() => text, _ = stop.changed() => None };
            let Some(text) = text else { break };
            if write.write_all(text.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    // Few are taken in before you said yes, so a program cannot fill the memory with requests.
    let (requests, waiting) = mpsc::channel(64);
    tokio::spawn(answer_all(me.clone(), waiting, close.clone()));
    let mut lines = Lines::new(read).at_most(LONGEST);
    loop {
        let text = tokio::select! { text = lines.next_line() => text, _ = closed.changed() => break };
        let Ok(Some(text)) = text else { break };
        let Ok(mut m) = serde_json::from_str::<Value>(&text) else { break };
        let (id, name) = (m["id"].take(), m["tool"].as_str().unwrap_or_default().to_string());
        if tool(&name).is_none() {
            me.send(&id, &Answer::error("unknown tool"));
            continue;
        }
        let who = cut(&tidy(m["client"].as_str().unwrap_or_default()).replace(['\n', '\t', '“', '”'], " "), 40);
        let args = Some(m["args"].take()).filter(|a| !a.is_null()).unwrap_or_else(|| json!({}));
        if requests.send(Request { id, who, tool: name, args }).await.is_err() {
            break;
        }
    }
    me.gone.store(true, Relaxed);
    let _ = close.send(true);
    let _ = on(move |a| a.tool_left(me.id)).await;
    let _ = writer.await;
}

/// Asks you once, and then passes the requests on in the order they came.
async fn answer_all(me: Arc<Client>, mut requests: mpsc::Receiver<Request>, close: watch::Sender<bool>) {
    let (mut allowed, heard) = (false, on(|a| a.notes.said).await.unwrap_or(0));
    let caller = Arc::new(Caller::new(heard));
    let (queue, mut queued) = mpsc::unbounded_channel::<Request>();
    // One after the other. Those about comments run beside them, because waiting for a comment can take long.
    let (mine, by) = (me.clone(), caller.clone());
    tokio::spawn(async move {
        while let Some(r) = queued.recv().await {
            let alive = mine.clone();
            let answer = call(&by, &r.who, &r.tool, r.args, move || !alive.gone.load(Relaxed)).await;
            mine.waiting.fetch_sub(1, Relaxed);
            mine.send(&r.id, &answer);
        }
    });
    while let Some(r) = requests.recv().await {
        if !allowed {
            let words = format!("A program calling itself “{}” wants to see and control this browser and read your comments.", r.who);
            allowed = super::approve(words, "Allow".into()).await && !me.gone.load(Relaxed);
            if !allowed {
                let no = Answer::error("The person did not allow this.");
                me.send(&r.id, &no);
                // The others were waiting for the same answer. The next one asks again.
                while let Ok(r) = requests.try_recv() {
                    me.send(&r.id, &no);
                }
                continue;
            }
            let (id, who, close) = (me.id, r.who.clone(), close.clone());
            let _ = on(move |a| a.tool_came(id, who, close)).await;
        }
        if let Some(bad) = wrong(&r.tool, &r.args) {
            me.send(&r.id, &Answer::error(bad));
            continue;
        }
        if me.waiting.fetch_add(1, Relaxed) >= MOST {
            me.waiting.fetch_sub(1, Relaxed);
            me.send(&r.id, &Answer::error("Too many calls at once. Wait for the answers first."));
            continue;
        }
        if r.tool.contains("comment") {
            let (me, caller) = (me.clone(), caller.clone());
            tokio::spawn(async move {
                let answer = call(&caller, &r.who, &r.tool, r.args, || true).await;
                me.waiting.fetch_sub(1, Relaxed);
                me.send(&r.id, &answer);
            });
        } else {
            let _ = queue.send(r);
        }
    }
}
