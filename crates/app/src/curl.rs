//! Custom cURL: a request from the list, or a new one, changed as you like and sent. It leaves by the same way as the space's pages, so a server's rules hold for it too.
//! The browser's saved cookies are neither added nor changed, and exactly the headers that you see are sent.
use crate::{
    app::{Answer, App, on_app},
    requests::recorder,
    saved::HERE,
    screens::NAME,
    seal::seal,
    server::WORK,
    tidy::tidy,
};
use base::machine::{Fault, Kind};
use engine::{decode, on_main, unpack};
use gate::{Asker, Gate, PASS, Reply, Request, send_direct};
use link::ThisComputer;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::task::AbortHandle;
use tools::{
    address::{is_local, port_of},
    curl::{check_request, to_curl},
};
use url::Url;

const LARGE: usize = 50_000_000;
/// Of a longer text only this much is shown. Saving it still writes all.
const SHOWN: usize = 2_000_000;
const PICTURE: usize = 3_000_000;
const BROKE: &str = "The connection broke before the whole response arrived.";

/// Finds the request that is chosen in the Network tab. WebKit's tools have no official place for this. If a later version changes inside, nothing is found and the panel says so.
const PICK: &str = "(() => { window.ownPick = ''; (async () => {
  const v = WI.tabBrowser.selectedTabContentView?.contentBrowser?.currentContentView, r = v?._selectedObject ?? v?._detailView?.representedObject; if (!r?.requestMethod) return null;
  const list = h => Object.entries(h ?? {}).map(([k, x]) => [k, String(x)]), got = r.finished ? await Promise.race([r.requestContent().catch(() => null), new Promise(d => setTimeout(d, 2500))]) : null;
  let text = null, b64 = null, c = got && !got.error ? r.currentRevision?.blobContent ?? r.content : null;
  if (typeof c === 'string') text = c.slice(0, 5e6); else if (c instanceof Blob && c.size < 5e6) b64 = await new Promise(d => { const f = new FileReader(); f.onload = () => d(f.result.split(',')[1] ?? ''); f.onerror = () => d(null); f.readAsDataURL(c); });
  return { method: r.requestMethod, url: r.url, headers: list(r.requestHeaders), body: r.requestData ?? null, status: r.statusCode ?? 0, word: r.statusText ?? '', answers: list(r.responseHeaders), ms: r.totalDuration > 0 ? Math.round(r.totalDuration * 1000) : null, text, b64 };
})().then(x => { ownPick = JSON.stringify(x); }, () => { ownPick = 'null'; }); return ''; })()";

type Pairs = Vec<(String, String)>;

/// A response that is still here, so that saving it never needs a second request.
struct Kept {
    id: u64,
    bytes: Vec<u8>,
    url: String,
    kind: String,
    text: Option<String>,
}

#[derive(Default)]
pub struct Curl {
    /// The last few.
    kept: VecDeque<Kept>,
    next: u64,
    /// Counts what was sent and stopped, so that one that waits for a server knows whether it is still wanted.
    turn: u32,
    /// The one that is on its way, and who waits for it.
    run: Option<(u32, AbortHandle)>,
}

pub struct Came<'a> {
    pub bytes: Vec<u8>,
    pub url: &'a str,
    pub status: u16,
    pub word: &'a str,
    pub headers: &'a [(String, String)],
    pub ms: Option<f64>,
    /// Where a redirect points.
    pub to: &'a str,
}

fn find<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map_or("", |(_, v)| v)
}

/// Undoes what a server packed. What cannot be undone stays as it is.
pub fn unpacked(bytes: Vec<u8>, headers: &[(String, String)]) -> Vec<u8> {
    let how = find(headers, "content-encoding").trim().to_ascii_lowercase();
    if how.is_empty() || bytes.is_empty() { bytes } else { unpack(&bytes, &how, LARGE).unwrap_or(bytes) }
}

/// The bytes as text, when that is what they are.
fn read(bytes: &[u8], kind: &str) -> Option<String> {
    static WAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)charset=["']?([\w-]+)"#).expect("a fixed pattern"));
    let low = kind.to_ascii_lowercase();
    let starts = ["audio/", "video/", "font/"].iter().any(|k| low.starts_with(k)) || (low.starts_with("image/") && !low.starts_with("image/svg"));
    if starts || ["octet-stream", "/pdf", "/zip", "/wasm"].iter().any(|k| low.contains(k)) {
        return None;
    }
    let way = WAY.captures(kind).map_or("utf-8", |c| c.get(1).map_or("", |m| m.as_str()));
    let text = if ["utf-8", "utf8"].iter().any(|w| way.eq_ignore_ascii_case(w)) {
        std::str::from_utf8(bytes).ok()?.strip_prefix('\u{feff}').map_or_else(|| String::from_utf8_lossy(bytes).into_owned(), str::to_owned)
    } else {
        decode(bytes, way)?
    };
    (!text.contains('\0')).then_some(text)
}

/// Lengths count as JavaScript counts them.
fn cut(text: &str, most: usize) -> (&str, bool) {
    if text.len() <= most {
        return (text, false);
    }
    let mut n = 0;
    for (at, c) in text.char_indices() {
        n += c.len_utf16();
        if n > most {
            return (&text[..at], true);
        }
    }
    (text, false)
}

fn word(status: u16) -> &'static str {
    #[rustfmt::skip]
    const WORDS: [(u16, &str); 63] = [
        (100, "Continue"), (101, "Switching Protocols"), (102, "Processing"), (103, "Early Hints"), (200, "OK"), (201, "Created"), (202, "Accepted"),
        (203, "Non-Authoritative Information"), (204, "No Content"), (205, "Reset Content"), (206, "Partial Content"), (207, "Multi-Status"), (208, "Already Reported"),
        (226, "IM Used"), (300, "Multiple Choices"), (301, "Moved Permanently"), (302, "Found"), (303, "See Other"), (304, "Not Modified"), (305, "Use Proxy"),
        (307, "Temporary Redirect"), (308, "Permanent Redirect"), (400, "Bad Request"), (401, "Unauthorized"), (402, "Payment Required"), (403, "Forbidden"), (404, "Not Found"),
        (405, "Method Not Allowed"), (406, "Not Acceptable"), (407, "Proxy Authentication Required"), (408, "Request Timeout"), (409, "Conflict"), (410, "Gone"),
        (411, "Length Required"), (412, "Precondition Failed"), (413, "Payload Too Large"), (414, "URI Too Long"), (415, "Unsupported Media Type"), (416, "Range Not Satisfiable"),
        (417, "Expectation Failed"), (418, "I'm a Teapot"), (421, "Misdirected Request"), (422, "Unprocessable Entity"), (423, "Locked"), (424, "Failed Dependency"),
        (425, "Too Early"), (426, "Upgrade Required"), (428, "Precondition Required"), (429, "Too Many Requests"), (431, "Request Header Fields Too Large"),
        (451, "Unavailable For Legal Reasons"), (500, "Internal Server Error"), (501, "Not Implemented"), (502, "Bad Gateway"), (503, "Service Unavailable"),
        (504, "Gateway Timeout"), (505, "HTTP Version Not Supported"), (506, "Variant Also Negotiates"), (507, "Insufficient Storage"), (508, "Loop Detected"),
        (509, "Bandwidth Limit Exceeded"), (510, "Not Extended"), (511, "Network Authentication Required"),
    ];
    WORDS.iter().find(|w| w.0 == status).map_or("", |w| w.1)
}

impl Curl {
    /// Keeps a response, and says what the screens show of it.
    pub fn answer(&mut self, came: Came) -> Value {
        let Came { bytes, url, status, word: said, headers, ms, to } = came;
        let kind = find(headers, "content-type").to_string();
        let text = read(&bytes, &kind);
        let plain = kind.split(';').next().unwrap_or_default();
        let is_picture = ["image/png", "image/jpeg", "image/gif", "image/webp"].iter().any(|p| kind.starts_with(p)) && bytes.len() < PICTURE;
        let picture = if is_picture {
            format!("data:{plain};base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes))
        } else {
            String::new()
        };
        let (shown, more) = text.as_deref().map_or((None, false), |t| {
            let (t, more) = cut(t, SHOWN);
            (Some(t), more)
        });
        self.next += 1;
        let out = json!({
            "id": self.next, "status": status, "word": if said.is_empty() { word(status) } else { said }, "ms": ms, "size": bytes.len(), "headers": headers, "type": kind, "to": to,
            "text": shown, "cut": more, "picture": picture,
        });
        self.kept.push_back(Kept { id: self.next, bytes, url: url.into(), kind, text });
        while self.kept.len() > 6 {
            self.kept.pop_front();
        }
        out
    }

    fn get(&self, id: &Value) -> Option<&Kept> {
        self.kept.iter().find(|k| Some(k.id) == id.as_u64())
    }
}

/// What a saved response is called.
fn name_for(url: &str) -> String {
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.\w{1,5}$").expect("a fixed pattern"));
    static ODD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}_-]+").expect("a fixed pattern"));
    let Ok(u) = Url::parse(url) else { return "response".into() };
    let Some(path) = percent_decoded(u.path()) else { return "response".into() };
    let last = path.split('/').rfind(|p| !p.is_empty()).unwrap_or_default();
    let name = ODD.replace_all(&END.replace(last, ""), "-").trim_matches('-').chars().take(60).collect::<String>();
    if name.is_empty() { u.host_str().unwrap_or("response").into() } else { name }
}

fn percent_decoded(path: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut b = path.bytes();
    while let Some(c) = b.next() {
        out.push(if c == b'%' { u8::from_str_radix(std::str::from_utf8(&[b.next()?, b.next()?]).ok()?, 16).ok()? } else { c });
    }
    String::from_utf8(out).ok()
}

fn ending(kind: &str, is_text: bool) -> &'static str {
    const ENDS: [(&str, &str); 13] = [
        ("json", "json"),
        ("html", "html"),
        ("xml", "xml"),
        ("csv", "csv"),
        ("javascript", "js"),
        ("css", "css"),
        ("png", "png"),
        ("jpeg", "jpg"),
        ("jpg", "jpg"),
        ("gif", "gif"),
        ("webp", "webp"),
        ("pdf", "pdf"),
        ("zip", "zip"),
    ];
    let found = ENDS.iter().find(|(word, _)| kind.contains(word)).map(|e| e.1);
    found.unwrap_or(if is_text || kind.starts_with("text/") { "txt" } else { "bin" })
}

pub fn capital(text: &str) -> String {
    let mut c = text.chars();
    let mut out: String = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    if !out.is_empty() && !out.ends_with('.') {
        out.push('.');
    }
    out
}

/// What went wrong on a way without a gate, in the words of the screens.
fn plain(why: &Fault, url: &str, place: &str) -> String {
    let port = port_of(url).unwrap_or(80);
    let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    match why.kind {
        // macOS has a sentence of its own for a name that nobody knows.
        Kind::Open(_) if why.words.contains("lookup address") => format!("No server was found with the name {host}."),
        Kind::Open(_) if why.words == "Connection refused" => format!("Nothing answers on port {port} of {}.", if is_local(url) { place } else { &host }),
        Kind::Timeout => "The server did not answer in time.".into(),
        Kind::Broken => "The request failed (ERR_CONNECTION_CLOSED).".into(),
        _ if why.words.ends_with('.') => why.words.clone(),
        _ => format!("The request failed ({}).", why.words),
    }
}

/// Where a request leaves: through a gate, or straight from this Mac.
enum Out {
    Gate(Gate),
    /// The gate of your own spaces.
    Own(Gate),
    Direct,
}

/// One request on its way out, and everything it needs, so that it can travel to another thread.
struct Going {
    out: Out,
    url: String,
    method: String,
    headers: Pairs,
    body: Vec<u8>,
    profile: gate::Profile,
    local: bool,
    machine: String,
    place: String,
    /// Reasons the gate of a server told, by `host:port`.
    reasons: Option<Arc<Mutex<HashMap<String, String>>>>,
}

impl Going {
    /// The address as the gate names it.
    fn target(&self) -> String {
        let host = Url::parse(&self.url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
        format!("{host}:{}", port_of(&self.url).unwrap_or(0))
    }

    fn reason(&self) -> Option<String> {
        self.reasons.as_ref()?.lock().ok()?.get(&self.target()).map(|w| capital(w))
    }

    /// An older reason must not be taken for this one's.
    fn forget(&self) {
        if let Some(Ok(mut all)) = self.reasons.as_ref().map(|r| r.lock()) {
            all.remove(&self.target());
        }
    }

    async fn ask(&self) -> Result<Reply, String> {
        let sealed = self.url.starts_with("https:");
        let mut headers = gate::Headers::default();
        for (k, v) in &self.headers {
            let same = headers.0.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(k));
            match same {
                Some((_, all)) => {
                    all.extend(if k.eq_ignore_ascii_case("cookie") { &b"; "[..] } else { &b", "[..] });
                    all.extend(v.as_bytes());
                }
                None => headers.push(k, v.as_bytes()),
            }
        }
        let request = Request { method: self.method.clone(), url: self.url.clone(), headers, body: gate::Body::whole(self.body.clone()) };
        let asker = Asker::new(self.profile);
        let words = |why: Fault| match self.out {
            Out::Gate(_) if why.kind != Kind::Broken => capital(&why.words),
            _ => plain(&why, &self.url, &self.place),
        };
        match &self.out {
            Out::Gate(gate) => {
                self.forget();
                // The person asked for this port themselves, once.
                let pass = if self.local { Some(gate.pass(port_of(&self.url).unwrap_or(0), sealed).map_err(words)?) } else { None };
                if sealed {
                    let reply = gate.carry_sealed(&asker, request, seal(self.local)).await;
                    drop(pass);
                    return reply.map_err(|why| self.reason().unwrap_or_else(|| words(why)));
                }
                let mut request = request;
                if let Some(pass) = &pass {
                    request.headers.push(PASS, pass.id().as_bytes().to_vec());
                }
                let reply = gate.carry(&asker, request).await;
                drop(pass);
                if reply.headers.has("x-ssh-browser") {
                    return Err(self.reason().unwrap_or_else(|| "The request was refused.".into()));
                }
                Ok(reply)
            }
            Out::Own(gate) => {
                self.forget();
                let reply = gate.carry_own(&asker, request, sealed.then(|| seal(self.local))).await;
                reply.map_err(|why| if matches!(why.kind, Kind::Other) { capital(&why.words) } else { plain(&why, &self.url, &self.place) })
            }
            Out::Direct => {
                let machine = ThisComputer::default();
                let record = recorder(self.machine.clone(), |_| false);
                send_direct(&machine, Some(&record), &asker, request, sealed.then(|| seal(self.local))).await.map_err(words)
            }
        }
    }

    /// Reads the whole answer. A redirect is only told: following it could hand your cookies to another site.
    async fn read(&self) -> Result<Read, String> {
        let mut reply = self.ask().await?;
        let headers: Pairs = reply
            .headers
            .0
            .iter()
            .map(|(k, v)| (k.clone(), String::from_utf8_lossy(v).into_owned()))
            .filter(|(k, _)| !k.eq_ignore_ascii_case(gate::MARK))
            .collect();
        if [301, 302, 303, 307, 308].contains(&reply.status)
            && let Some(to) = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("location"))
        {
            let to = Url::parse(&self.url).ok().and_then(|u| u.join(&to.1).ok()).map(String::from).unwrap_or_default();
            // Nobody reads the rest, but the list should say how it ended.
            let (status, rest) = (reply.status, reply.body);
            tokio::spawn(tokio::time::timeout(Duration::from_secs(5), rest.all(1_000_000)));
            return Ok(Read { status, word: String::new(), headers, bytes: Vec::new(), to });
        }
        let mut bytes = Vec::new();
        while let Some(part) = reply.body.next().await {
            bytes.extend(part.map_err(|_| BROKE.to_string())?);
            if bytes.len() > LARGE {
                return Err(format!("The response is larger than 50 MB, so {NAME} stopped reading it."));
            }
        }
        let bytes = unpacked(bytes, &headers);
        Ok(Read { status: reply.status, word: reply.reason.clone(), headers, bytes, to: String::new() })
    }
}

struct Read {
    status: u16,
    word: String,
    headers: Pairs,
    bytes: Vec<u8>,
    to: String,
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn pairs(v: &Value) -> Pairs {
    v.as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_str()?.into()))).collect()
}

impl App {
    /// How a request of this space leaves.
    fn way_out(&self, space: &str) -> Out {
        if let Some(gate) = self.servers.get(space).and_then(|s| s.gate()) {
            return Out::Gate(gate.clone());
        }
        self.own_gate().map_or(Out::Direct, |gate| Out::Own(gate.clone()))
    }

    fn there(&self, space: &str) -> bool {
        self.is_local(space) || self.servers.contains_key(space)
    }

    fn send_curl(&mut self, d: &Value) -> Result<Going, String> {
        let space = string(&d["space"]);
        if !self.there(space) {
            return Err("That space is gone.".into());
        }
        if self.status_of(space) != "up" {
            return Err(format!("Connect to {} first.", self.machine_of(space)));
        }
        let q = check_request(d).map_err(|e| e.words)?;
        let port = port_of(&q.url).unwrap_or(0);
        if engine::UNSAFE.contains(&port) {
            return Err(format!("Browsers do not allow port {port}, because other kinds of programs use it."));
        }
        let (local, machine) = (is_local(&q.url), self.machine_of(space));
        let profile = if local || d["profile"] == "dev" { gate::Profile::Dev } else { gate::Profile::Web };
        self.requests.of(&machine).expect(q.method.clone(), q.url.clone());
        Ok(Going {
            out: self.way_out(space),
            url: q.url,
            method: q.method,
            headers: q.headers,
            body: q.body.into_bytes(),
            profile,
            local,
            place: if machine == HERE { HERE.into() } else { machine.clone() },
            machine,
            reasons: Some(self.servers.get(space).map_or_else(|| self.own_reasons(), |s| s.reasons.clone())),
        })
    }

    fn curl_when_up(&mut self, exit: &str, d: Value) -> Option<Result<Answer, String>> {
        let (mine, reply, name) = (self.requests.curl.turn, self.reply.take()?, exit.to_string());
        self.when_up(
            exit,
            Box::new(move |a, up| {
                let failed = match up {
                    _ if a.requests.curl.turn != mine => json!({ "stopped": true }),
                    Err(why) => json!({ "failed": format!("Websites here open through {name}, and it is not connected. {why}").trim() }),
                    Ok(()) => {
                        a.reply = Some(reply);
                        if let Some(Ok(Some(answer))) = a.act_on_request("curlSend", &d) {
                            crate::server::answer(a.reply.take(), &answer);
                        }
                        return;
                    }
                };
                crate::server::answer(Some(reply), &failed);
            }),
        );
        Some(Ok(None))
    }

    fn stop_curl(&mut self) {
        self.requests.curl.turn += 1;
        if let Some((id, task)) = self.requests.curl.run.take() {
            task.abort();
            self.give(id, &json!({ "stopped": true }));
        }
    }

    fn sent_curl(&mut self, id: u32, url: &str, began: Instant, got: Result<Read, String>) {
        if self.requests.curl.run.as_ref().is_none_or(|r| r.0 != id) {
            return;
        }
        self.requests.curl.run = None;
        let answer = match got {
            Err(why) => json!({ "failed": why }),
            Ok(r) => {
                let ms = Some(began.elapsed().as_millis() as f64);
                self.requests.curl.answer(Came { bytes: r.bytes, url, status: r.status, word: &r.word, headers: &r.headers, ms, to: &r.to })
            }
        };
        self.give(id, &answer);
    }

    /// Shows the panel, and then tells it what to edit: it cannot hear that before it is drawn.
    pub fn edit_request(&mut self, draft: &Value) {
        let _ = self.act("pane", &json!({ "name": "net", "stay": true }));
        self.draw_now();
        self.tell("curl", draft);
    }

    fn blank_request(&mut self) {
        let space = self.space.clone();
        let tab = self.in_space(&space).into_iter().find(|&i| self.tabs[i].view.is_some() && !self.tabs[i].url.is_empty());
        let url = tab
            .and_then(|i| Url::parse(&self.tabs[i].url).ok())
            .map(|u| u.origin().ascii_serialization())
            .filter(|o| o != "null")
            .map_or_else(String::new, |o| o + "/");
        let profile = tab.map_or("web", |i| self.tabs[i].profile);
        let draft = self.draft(&space, profile, "GET", &url, &[("Accept".into(), "application/json".into())]);
        self.edit_request(&draft);
    }

    /// Looks whether the developer tools have said which request is chosen.
    fn ask_picked(&mut self, tab: u32, tries: u32) {
        let Some(tools) = self.at(tab).and_then(|i| self.tabs[i].dev.as_ref()) else { return self.picked(tab, None) };
        let main = self.main;
        tools.ask(if tries == 0 { PICK } else { "String(window.ownPick ?? 'null')" }, move |said| {
            // What comes back is JSON, and in it our text is JSON once more. An empty one: not yet.
            let said = said.ok().and_then(|t| serde_json::from_str::<String>(&t).ok());
            if said.as_deref() == Some("") && tries < 40 {
                engine::later(Duration::from_millis(100), move |_| {
                    on_app(|a| a.ask_picked(tab, tries + 1));
                });
                return;
            }
            let said = said.and_then(|t| serde_json::from_str::<Value>(&t).ok());
            engine::soon(main, move |_| {
                on_app(|a| a.picked(tab, said));
            });
        });
    }

    fn picked(&mut self, tab: u32, said: Option<Value>) {
        let (Some(q), Some(i)) = (said.filter(Value::is_object), self.at(tab)) else { return self.toast("Click a request in the Network tab first", None) };
        let url = string(&q["url"]).to_string();
        if !url.starts_with("http:") && !url.starts_with("https:") {
            return self.toast("Only http and https requests can be sent again", None);
        }
        let (headers, mut got) = (pairs(&q["headers"]), pairs(&q["answers"]));
        let bytes = q["text"].as_str().map(|t| t.as_bytes().to_vec());
        if bytes.is_some()
            && let Some((_, kind)) = got.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        {
            // It has been decoded already.
            static WAY: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)charset=[^;]+").expect("a fixed pattern"));
            *kind = WAY.replace(kind, "charset=utf-8").into_owned();
        }
        let bytes = bytes.or_else(|| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, q["b64"].as_str()?).ok());
        let (space, profile) = (self.tabs[i].space.clone(), self.tabs[i].profile);
        let mut draft = self.draft(&space, profile, string(&q["method"]), &url, &headers);
        let file = q["body"].is_null() && find(&headers, "content-type").to_ascii_lowercase().contains("multipart");
        (draft["body"], draft["lost"]) = (json!(string(&q["body"])), json!(if file { "file" } else { "" }));
        let status = q["status"].as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
        if let Some(bytes) = bytes.filter(|_| status > 0) {
            draft["reply"] =
                self.requests.curl.answer(Came { bytes, url: &url, status, word: string(&q["word"]), headers: &got, ms: q["ms"].as_f64(), to: "" });
        }
        self.edit_request(&draft);
    }

    fn save_answer(&mut self, id: &Value) {
        let Some(k) = self.requests.curl.get(id) else { return self.toast("That response is no longer kept. Send the request again.", None) };
        let (mut bytes, mut end) = (k.bytes.clone(), ending(&k.kind, k.text.is_some()));
        if let Some(tidied) = k.text.as_deref().filter(|t| t.len() < 20_000_000).and_then(tidy) {
            (bytes, end) = ((tidied + "\n").into_bytes(), "json");
        }
        let name = format!("{}.{end}", name_for(&k.url));
        let folder = std::env::home_dir().map(|h| h.join("Downloads"));
        engine::save_as(self.main, None, &name, folder.as_deref(), move |to| {
            let Some(to) = to else { return };
            let done = std::fs::write(&to, &bytes);
            let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
            on_app(|a| match done {
                Ok(()) => a.toast(&format!("Saved {name}"), Some(json!({ "label": "Show", "act": "reveal", "data": to.to_string_lossy() }))),
                Err(_) => a.toast("The response could not be saved there", None),
            });
        });
    }

    /// Puts text on the clipboard. A test only writes it down, because the clipboard is the person's.
    fn copy(&self, text: &str) {
        if self.passing { println!("copied: {text}") } else { engine::copy(self.main, text) }
    }

    fn copy_curl(&mut self, d: &Value) -> Value {
        static SECRET: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)cookie|auth|token|key|secret").expect("a fixed pattern"));
        let text = match to_curl(d) {
            Ok(text) => text,
            Err(why) => {
                self.toast(&why.words, None);
                return Value::Null;
            }
        };
        self.copy(&text);
        let secret = pairs(&d["headers"]).iter().any(|(k, _)| SECRET.is_match(k));
        self.toast(if secret { "Copied with its cookies and logins. Share it with care." } else { "Copied as cURL" }, None);
        json!(text)
    }

    pub fn act_on_curl(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        match kind {
            "curlNew" => self.blank_request(),
            "curlDev" => match self.current().map(|i| self.tabs[i].id) {
                Some(tab) => self.ask_picked(tab, 0),
                None => self.toast("Click a request in the Network tab first", None),
            },
            "curlSend" => {
                self.stop_curl();
                if self.is_local(string(&d["space"])) {
                    match self.own_way(string(&d["url"])) {
                        Err(why) => return Some(Ok(Some(json!({ "failed": why })))),
                        // As for a page: the server connects by itself first.
                        Ok(Some(exit)) => return self.curl_when_up(&exit, d.clone()),
                        Ok(None) => self.reroute(),
                    }
                }
                let going = match self.send_curl(d) {
                    Ok(going) => going,
                    Err(why) => return Some(Ok(Some(json!({ "failed": why })))),
                };
                let reply = self.reply.take()?;
                let (id, began) = (self.hold(reply), Instant::now());
                let task = WORK.spawn(async move {
                    let got = going.read().await;
                    on_main(move |_| on_app(|a| a.sent_curl(id, &going.url, began, got)));
                });
                self.requests.curl.run = Some((id, task.abort_handle()));
            }
            "curlStop" => self.stop_curl(),
            "curlSave" => self.save_answer(d),
            "curlCopy" => return Some(Ok(Some(self.copy_curl(d)))),
            "curlCopyAnswer" => {
                if let Some(text) = self.requests.curl.get(d).and_then(|k| k.text.as_deref()).filter(|t| !t.is_empty()) {
                    self.copy(&tidy(text).unwrap_or_else(|| text.into()));
                    self.toast("Response copied", None);
                }
            }
            "curlCookies" => {
                let (space, url) = (string(&d["space"]), string(&d["url"]));
                let kind = if is_local(url) || d["profile"] == "dev" { "dev" } else { "web" };
                let own = format!("this-computer-{kind}");
                let (reply, main) = (self.reply.take()?, self.main);
                let id = self.hold(reply);
                let store = if self.is_local(space) { self.profiles.get(&own) } else { self.servers.get(space).and_then(|s| s.profiles.get(kind)) };
                let Some(store) = store else {
                    self.give(id, &json!([]));
                    return Some(Ok(None));
                };
                store.cookies(url, move |all| {
                    let all: Pairs = all.split("; ").filter_map(|c| c.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
                    engine::soon(main, move |_| on_app(|a| a.give(id, &json!(all))));
                });
            }
            _ => return None,
        }
        Some(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use super::{Came, Curl, Fault, Kind, capital, cut, ending, name_for, plain, read, unpacked};

    #[test]
    fn reads_text_only_when_it_is_text() {
        assert_eq!(read(b"\xef\xbb\xbf{}", "application/json").as_deref(), Some("{}"));
        assert_eq!(read(b"caf\xe9", "text/plain; charset=iso-8859-1").as_deref(), Some("café"));
        for (bytes, kind) in
            [(&b"caf\xe9"[..], "text/plain"), (b"a\0b", ""), (b"abc", "image/png"), (b"abc", "application/pdf"), (b"abc", "text/plain; charset=nonsense")]
        {
            assert_eq!(read(bytes, kind), None, "{kind}");
        }
        assert_eq!(read(b"<svg/>", "image/svg+xml").as_deref(), Some("<svg/>"));
        assert_eq!(cut("aé😀b", 4), ("aé😀", true));
    }

    #[test]
    fn says_what_came() {
        let mut c = Curl::default();
        let headers = [("Content-Type".to_string(), "image/png".to_string())];
        let of = |bytes: &[u8]| Came { bytes: bytes.to_vec(), url: "http://a/", status: 404, word: "", headers: &headers, ms: Some(5.), to: "" };
        let a = c.answer(of(b"hi"));
        assert_eq!(
            (&a["word"], &a["text"], &a["picture"], &a["size"], &a["cut"]),
            (&"Not Found".into(), &serde_json::Value::Null, &"data:image/png;base64,aGk=".into(), &2.into(), &false.into())
        );
        (0..6).for_each(|_| drop(c.answer(of(b"x"))));
        assert!(c.get(&1.into()).is_none() && c.get(&7.into()).is_some());
        let packed = [("content-encoding".to_string(), "br".to_string())];
        assert_eq!(unpacked(b"as it was".to_vec(), &packed), b"as it was");
    }

    #[test]
    fn names_what_is_saved() {
        for (url, name) in [
            ("http://a.example/x/users%20list.json?a", "users-list"),
            ("http://a.example/", "a.example"),
            ("http://a.example/%ff", "response"),
            ("http://a.example/--/", "a.example"),
        ] {
            assert_eq!(name_for(url), name);
        }
        assert_eq!((ending("application/json", true), ending("text/x", true), ending("", false), ending("", true)), ("json", "txt", "bin", "txt"));
        let say = |kind, words: &str, url: &str| plain(&Fault::new(kind, words), url, "This Mac");
        assert_eq!(say(Kind::Open(2), "Connection refused", "http://localhost:81/"), "Nothing answers on port 81 of This Mac.");
        assert_eq!(
            say(Kind::Open(2), "failed to lookup address information: nodename nor servname provided", "https://a.example/"),
            "No server was found with the name a.example."
        );
        assert_eq!(say(Kind::Open(2), "No route to host", "http://a.example/"), "The request failed (No route to host).");
        assert_eq!((capital("nothing answers"), capital("Yes."), capital("")), ("Nothing answers.".into(), "Yes.".into(), String::new()));
    }
}
