//! The Model Context Protocol, tools only, one JSON message per line.
use crate::{
    js,
    tools::{instructions, tool, tools},
};
use base::machine::Fault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io,
    sync::{Mutex, PoisonError},
};
use tokio::io::{AsyncRead, AsyncReadExt};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What the browser is called: by people, by programs, and which version it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub name: String,
    pub id: String,
    pub version: String,
}

/// What a tool found. This is also how it travels between the browser and the program an AI tool starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Answer {
    pub text: String,
    /// Whatever a website wrote, kept apart from the app's own words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside: Option<String>,
    /// A JPEG picture in base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_error: bool,
}

impl Answer {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self { is_error: true, ..Self::text(text) }
    }
}

/// One conversation with an AI tool. `call` runs a tool: it gets the name of the program that asks, the tool and its arguments.
pub struct Mcp<C> {
    about: About,
    call: C,
    client: Mutex<String>,
}

impl<C, F> Mcp<C>
where
    C: Fn(String, String, Value) -> F,
    F: Future<Output = Result<Answer, Fault>>,
{
    pub fn new(about: About, call: C) -> Self {
        Self { about, call, client: Mutex::new("An AI tool".into()) }
    }

    /// Answers one message. Nothing if it needs no reply. Several may be under way at once.
    pub async fn handle(&self, message: &Value) -> Option<Value> {
        let has = |key: &str| message.get(key).is_some_and(|v| !v.is_null());
        // A whole number is sent back without `.0`, as the original does: some clients compare the text.
        let id = message.get("id").map(|id| if id.is_f64() { js::number(id.as_f64().unwrap_or_default()) } else { id.clone() });
        let no = |code: i32, words: &str| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": words } }));
        let method = message.get("method").and_then(Value::as_str).filter(|_| message.get("jsonrpc").is_some_and(|v| v == "2.0"));
        let Some(method) = method else {
            let answers = message.get("result").is_some() || message.get("error").is_some();
            return if has("id") && !answers { no(-32600, "invalid request") } else { None };
        };
        if !has("id") {
            return None; // a notification needs no reply
        }
        let reply = |result: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        let params = &message["params"];
        match method {
            "initialize" => reply(self.welcome(params)),
            "ping" => reply(json!({})),
            "tools/list" => reply(json!({ "tools": tools() })),
            "tools/call" => match params["name"].as_str().filter(|name| tool(name).is_some()) {
                Some(name) => reply(self.run(name, &params["arguments"]).await),
                None => no(-32602, &format!("there is no tool called {}", params.get("name").map_or("undefined".into(), js::string))),
            },
            _ => no(-32601, &format!("{method} is not supported")),
        }
    }

    fn welcome(&self, params: &Value) -> Value {
        let info = &params["clientInfo"];
        let mut client = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(name) = [&info["title"], &info["name"]].into_iter().find(|v| !v.is_null()) {
            *client = js::string(name);
        }
        *client = js::cut(&client, 60);
        let asked = params["protocolVersion"].as_str().filter(|v| VERSIONS.contains(v));
        json!({
            "protocolVersion": asked.unwrap_or(VERSIONS[0]),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": self.about.id, "title": format!("{} browser", self.about.name), "version": self.about.version },
            "instructions": instructions(&self.about.name),
        })
    }

    async fn run(&self, name: &str, args: &Value) -> Value {
        let client = self.client.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let args = if args.is_null() { json!({}) } else { args.clone() };
        let answer = (self.call)(client, name.into(), args).await.unwrap_or_else(|e| Answer::error(e.words));
        let some = |t: Option<String>| t.filter(|t| !t.is_empty());
        let words = [some(Some(answer.text)), some(answer.outside)].into_iter().flatten().map(|t| json!({ "type": "text", "text": t }));
        let picture = some(answer.image).map(|data| json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }));
        json!({ "content": words.chain(picture).collect::<Vec<_>>(), "isError": answer.is_error })
    }
}

/// The longest line that is read. The original has no limit of its own; this is where JavaScript gives up on a text, which ended the connection there too.
pub const LONGEST: usize = (1 << 29) - 24;
const PIECE: usize = 64 * 1024;

/// Reads a stream line by line. Lines come out trimmed, empty ones are left out, and so is a last one that never ended.
pub struct Lines<R> {
    from: R,
    held: Vec<u8>,
    /// Where the next line starts in `held`, and how far it was searched for its end. Each byte is looked at once, however small the pieces are.
    start: usize,
    seen: usize,
    most: usize,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub fn new(from: R) -> Self {
        Self { from, held: Vec::new(), start: 0, seen: 0, most: LONGEST }
    }

    /// Takes lines of at most this many bytes, where less than `LONGEST` is enough.
    pub fn at_most(self, most: usize) -> Self {
        Self { most, ..self }
    }

    /// The next line, or nothing at the end. After a line that is too long there is only the same error again. Nothing is lost if this is dropped while it waits.
    pub async fn next_line(&mut self) -> io::Result<Option<String>> {
        loop {
            let end = self.held[self.seen..].iter().position(|b| *b == b'\n').map(|at| self.seen + at);
            self.seen = end.unwrap_or(self.held.len());
            if self.seen - self.start > self.most {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "a line is too long"));
            }
            if let Some(end) = end {
                let line = String::from_utf8_lossy(&self.held[self.start..end]);
                let line = js::trim(&line).to_owned();
                (self.start, self.seen) = (end + 1, end + 1);
                if !line.is_empty() {
                    return Ok(Some(line));
                }
                continue;
            }
            self.make_room();
            if self.from.read_buf(&mut self.held).await? == 0 {
                return Ok(None);
            }
        }
    }

    /// Drops the lines that were given out, and the room a very long one needed.
    fn make_room(&mut self) {
        self.held.drain(..self.start);
        (self.seen, self.start) = (self.seen - self.start, 0);
        if self.held.is_empty() && self.held.capacity() > 16 * PIECE {
            self.held = Vec::new();
        }
        if self.held.capacity() - self.held.len() < PIECE / 4 {
            self.held.reserve(PIECE);
        }
    }
}
