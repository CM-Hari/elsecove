//! AI tools: who may use the browser, what they are asked first, and what the screens show of it.
pub mod connector;
mod run;
mod socket;
mod words;

pub use words::{one_line, place};

use crate::{
    app::{Answer, App, Tab, on_app},
    phone::Acting,
    reach::on,
    saved::HERE,
};
use engine::later;
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::sync::{oneshot, watch};
use tools::{
    address::is_local,
    redact::{clean_url, redact, start, tidy},
};

/// A page stays awake this long after a tool used it, even if other windows cover it.
const AWAKE: Duration = Duration::from_secs(30);
const PATIENCE: Duration = Duration::from_secs(120);
const MOST_A_SECOND: u32 = 300;

/// A question from a tool, shown as a bar above the page.
struct Prompt {
    id: u32,
    text: String,
    yes: String,
    answer: oneshot::Sender<bool>,
}

struct Client {
    id: u32,
    name: String,
    close: watch::Sender<bool>,
}

#[derive(Default)]
pub struct Ai {
    sock: PathBuf,
    /// The place where the connector looks by itself.
    usual: bool,
    prompts: Vec<Prompt>,
    clients: Vec<Client>,
    /// Sites you said yes to. A tool that has read something private must not be able to send it to a site of its own choosing.
    sites: HashSet<String>,
    last: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq)]
enum Driven {
    Now,
    Until(Instant),
}

/// What tools have to do with a tab.
#[derive(Default)]
pub struct Mark {
    pub on: bool,
    /// The phone beside this tab was opened for a tool.
    phone: bool,
    turn: u32,
    /// A tool acts in it, or did so last at this time.
    driven: Option<Driven>,
    /// The site it was on when the tool began.
    began: String,
    /// Errors and warnings since the page loaded.
    log: VecDeque<(&'static str, String)>,
    /// How many came in this second. A page that writes thousands of them must not keep the app busy.
    burst: Option<(Instant, u32)>,
}

impl Mark {
    pub fn new_page(&mut self) {
        self.log.clear();
    }

    pub fn note(&mut self, level: &'static str, text: &str) {
        let (since, n) = self.burst.filter(|b| b.0.elapsed() < Duration::from_secs(1)).unwrap_or((Instant::now(), 0));
        self.burst = Some((since, n + 1));
        if n >= MOST_A_SECOND {
            return;
        }
        let text = tidy(&redact(&clean_links(&start(text, 4000))));
        self.log.push_back((level, crate::history::cut(&text, 1000)));
        if self.log.len() > 200 {
            self.log.pop_front();
        }
    }
}

/// Takes codes and logins out of the addresses in a text.
fn clean_links(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = [rest.find("http://"), rest.find("https://")].into_iter().flatten().min() {
        let (before, link) = rest.split_at(at);
        let end = link.find(|c: char| c.is_whitespace() || "\"'<>)".contains(c)).unwrap_or(link.len());
        out += before;
        out += &clean_url(&link[..end]);
        rest = &link[end..];
    }
    out + rest
}

fn host(url: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    host.strip_prefix("www.").map_or(host.clone(), Into::into)
}

/// Asks the person. No answer in two minutes is a no.
async fn approve(text: String, yes: String) -> bool {
    let Ok((id, told)) = on(move |a| a.prompt(text, yes)).await else { return false };
    match tokio::time::timeout(PATIENCE, told).await {
        Ok(answer) => answer.unwrap_or(false),
        Err(_) => {
            let _ = on(move |a| a.answer_prompt(id, false)).await;
            false
        }
    }
}

impl App {
    /// Lets AI tools find the browser.
    pub fn listen_for_tools(&mut self, folder: &Path, usual: bool) {
        (self.ai.sock, self.ai.usual) = (folder.join("ai.sock"), usual);
        if let Err(e) = socket::listen(&self.ai.sock) {
            eprintln!("AI tools cannot connect: {e}");
        }
    }

    pub fn stop_listening(&self) {
        let _ = std::fs::remove_file(&self.ai.sock);
    }

    // ---- the person's word ----
    fn prompt(&mut self, text: String, yes: String) -> (u32, oneshot::Receiver<bool>) {
        self.next += 1;
        let (answer, told) = oneshot::channel();
        self.ai.prompts.push(Prompt { id: self.next, text, yes, answer });
        self.push();
        (self.next, told)
    }

    fn answer_prompt(&mut self, id: u32, yes: bool) {
        if let Some(i) = self.ai.prompts.iter().position(|p| p.id == id) {
            let _ = self.ai.prompts.remove(i).answer.send(yes);
            self.push();
        }
    }

    pub fn prompted(&self) -> Value {
        self.ai.prompts.first().map_or(Value::Null, |p| json!({ "id": p.id, "text": p.text, "yes": p.yes }))
    }

    // ---- who is connected ----
    fn tool_came(&mut self, id: u32, name: String, close: watch::Sender<bool>) {
        self.ai.clients.push(Client { id, name, close });
        self.push();
    }

    fn tool_left(&mut self, id: u32) {
        self.ai.clients.retain(|c| c.id != id);
        self.push();
    }

    pub fn tools_here(&self) -> Vec<Value> {
        self.ai.clients.iter().map(|c| json!({ "id": c.id, "name": c.name })).collect()
    }

    /// What to paste into an AI tool so it can use this browser. The place of a trial copy goes along, so tests never reach the real one.
    fn setup(&self, kind: &str) -> Option<String> {
        let me = std::env::current_exe().ok()?.to_string_lossy().into_owned();
        let (id, key, sock) = (env!("PRODUCT_ID"), crate::own_key("SOCK"), self.ai.sock.to_string_lossy());
        #[cfg(unix)]
        let q = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
        // No name of a file can have a quote mark in it there, and these are the ones that all of its shells understand.
        #[cfg(windows)]
        let q = |s: &str| format!("\"{s}\"");
        // Windows has no `env`, so there the AI tool is told.
        let (told, env) = match (self.ai.usual, cfg!(windows)) {
            (true, _) => Default::default(),
            (_, true) => (format!("--env {} ", q(&format!("{key}={sock}"))), String::new()),
            _ => (String::new(), format!("env {key}={} ", q(&sock))),
        };
        let run = format!("{env}{} {}", q(&me), connector::WORD);
        match kind {
            "claude" => Some(format!("claude mcp add --scope user {id} {told}-- {run}")),
            "codex" => Some(format!("codex mcp add {id} {told}-- {run}")),
            "json" => {
                let env = if self.ai.usual { json!({}) } else { json!({ key: sock }) };
                serde_json::to_string_pretty(&json!({ "mcpServers": { id: { "command": me, "args": [connector::WORD], "env": env } } })).ok()
            }
            _ => None,
        }
    }

    pub fn act_on_tools(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        Some(Ok(match kind {
            "prompt" => {
                self.answer_prompt(d["id"].as_u64()? as u32, d["yes"] == true);
                None
            }
            "setup" => Some(json!(self.setup(d.as_str()?))),
            "copySetup" => {
                let text = self.setup(d.as_str()?);
                if let Some(text) = &text {
                    engine::copy(self.main, text);
                }
                Some(json!(text))
            }
            "dropTool" => {
                if let Some(c) = self.ai.clients.iter().find(|c| d.as_u64() == Some(c.id.into())) {
                    c.close.send_replace(true);
                }
                None
            }
            _ => return None,
        }))
    }

    // ---- the page a tool works in ----
    /// The address the page is really on.
    fn really_at(t: &Acting) -> String {
        t.view.map(engine::View::address).unwrap_or_default()
    }

    /// The page in front, or the phone beside it once a tool has asked for one.
    fn in_front(&self) -> Option<u32> {
        let t = &self.tabs[self.current()?];
        let phone = self.phone_of(t.id).filter(|_| t.ai.phone).map(|i| self.phones[i].id);
        phone.or(Some(t.id)).filter(|&id| self.acting(id).is_some_and(|a| a.view.is_some()))
    }

    fn drive(&mut self, id: u32) {
        let Some(at) = self.acting(id).map(|t| host(&Self::really_at(&t))) else { return };
        let strange = self.strange(id).is_some();
        if let Some(mark) = self.mark(id) {
            if !strange {
                mark.began = at;
            }
            mark.driven = Some(Driven::Now);
        }
    }

    fn drove(&mut self, id: u32) {
        if let Some(mark) = self.mark(id) {
            mark.driven = Some(Driven::Until(Instant::now()));
        }
    }

    /// The site a tool's action has led this page to, if it is one you did not say yes to. Once you click or type in it yourself, it counts as yours.
    fn strange(&self, id: u32) -> Option<String> {
        let t = self.acting(id)?;
        let url = Self::really_at(&t);
        let to = host(&url);
        let touched = t.view.and_then(engine::View::touched);
        let led = match t.mark.driven? {
            Driven::Now => true,
            Driven::Until(when) => touched.is_none_or(|at| when >= at),
        };
        let known = |x: &Tab| x.id != t.tab && x.view.is_some() && x.ai.driven.is_none() && host(&x.url) == to;
        (led && !to.is_empty() && to != t.mark.began && !is_local(&url) && !self.ai.sites.contains(&to) && !self.tabs.iter().any(known)).then_some(to)
    }

    /// Keeps the page in front fully awake while a tool works in it and for half a minute after.
    fn stir(&mut self) {
        self.ai.last = Some(Instant::now());
        if let Some(view) = self.current().and_then(|i| self.tabs[i].view.as_ref()) {
            view.awake(true);
        }
        later(AWAKE + Duration::from_millis(100), |_| {
            on_app(|a| {
                if a.ai.last.is_some_and(|t| t.elapsed() >= AWAKE) {
                    a.tabs.iter().filter_map(|t| t.view.as_ref()).for_each(|v| v.awake(a.passing));
                }
            });
        });
    }

    /// The tab shows that a tool works in it, until 4 seconds after.
    fn worked(&mut self) {
        let Some(i) = self.current().filter(|&i| self.tabs[i].view.is_some()) else { return };
        let mark = &mut self.tabs[i].ai;
        mark.on = true;
        mark.turn += 1;
        let (id, turn) = (self.tabs[i].id, self.tabs[i].ai.turn);
        self.push();
        later(Duration::from_secs(4), move |_| {
            on_app(|a| {
                if let Some(i) = a.at(id).filter(|&i| a.tabs[i].ai.turn == turn) {
                    a.tabs[i].ai.on = false;
                    a.push();
                }
            });
        });
    }

    /// Websites of your own spaces can leave through a server. Connecting to one is for the person, here as anywhere else.
    fn shut(&self, space: &str, url: &str) -> Option<String> {
        let exit = &self.store.now.exit;
        let closed = self.is_local(space) && !is_local(url) && !exit.is_empty() && !matches!(self.status_of(exit), "up" | "down");
        closed.then(|| format!("Websites on {HERE} open through {exit}, which is not connected. Ask the person to connect to it in {}.", crate::screens::NAME))
    }

    /// The spaces that can be used now: the one in front first.
    fn open_spaces(&self) -> Vec<String> {
        let mut all = vec![self.space.clone()];
        all.extend(self.store.now.order.iter().filter(|n| **n != self.space).cloned());
        all.retain(|n| self.status_of(n) == "up");
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_no_secrets() {
        let mut m = Mark::default();
        m.note("error", "failed (https://user:hunter22@a.example/x?token=abcdef123456&q=1) token=abcdef123456 \u{200b}end");
        assert_eq!(m.log[0].1, "failed (https://hidden:[hidden]@a.example/x?token=[hidden]&q=1) token=[hidden] end");
        for i in 0..299 {
            m.note("warning", &format!("{i}"));
        }
        assert_eq!((m.log.len(), m.log[0].1.as_str()), (200, "99"));
        assert_eq!((host("https://www.example.com/x"), host("x")), ("example.com".into(), String::new()));
    }
}
