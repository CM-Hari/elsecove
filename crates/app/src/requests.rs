//! The Connections pane: every request that pages make, and what the machine itself has open.
//!
//! What passes a gate comes from there, whole. What is encrypted, a script in the page tells, and that is less. All of it stays in memory, only for the person:
//! it holds cookies and logins, so nothing here is written to disk, printed, or given to AI tools.
use crate::{
    app::{Answer, App, on_app},
    curl::{Came, Curl, unpacked},
    screens::NAME,
    server::WORK,
};
use engine::{Reply, Teller, on_main};
use facts::traffic::{About, Ending, Headers, Request, Traffic, connections};
use gate::record::{Kept, Record, Step, Way};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    hash::{BuildHasher, Hasher, RandomState},
    sync::Arc,
};
use tools::{address::pretty, curl::kept};
use url::Url;

const BETWEEN: &str = "(() => { const app = webkit.messageHandlers.own; let open = false;
  addEventListener('THE KEY', async e => { const yes = (await app.postMessage(String(e.detail))) === 'open'; if (yes !== open) { open = yes; dispatchEvent(new CustomEvent('THE KEY.', { detail: yes })); } }); })();";

/// Numbers of requests that a page told about. Those of a gate are far below.
const TOLD: u64 = 1 << 63;

pub struct Requests {
    /// By machine: all your own spaces share one list.
    all: HashMap<String, Traffic>,
    pub curl: Curl,
    /// The script for pages whose http a gate sees, the one for those without, and what stands between them and the app.
    inside: [String; 2],
    between: String,
}

impl Default for Requests {
    fn default() -> Self {
        // A page that knew this could make up requests of its own, and nothing else.
        let word = || RandomState::new().build_hasher().finish();
        let key = format!("{:x}{:x}", word(), word());
        let inside = |plain: &str| include_str!("watch.js").replacen("THE KEY", &key, 1).replacen("'PLAIN'", plain, 1);
        Self { all: HashMap::new(), curl: Curl::default(), inside: [inside("false"), inside("true")], between: BETWEEN.replace("THE KEY", &key) }
    }
}

impl Requests {
    pub fn of(&mut self, machine: &str) -> &mut Traffic {
        self.all.entry(machine.into()).or_insert_with(|| Traffic::new(NAME))
    }

    /// For the pages of a space. `gated`: their http goes through a gate.
    pub fn teller(&self, gated: bool) -> Option<Teller<'_>> {
        Some(Teller { inside: &self.inside[usize::from(!gated)], between: &self.between })
    }
}

/// Brings what passes a gate to the list of its machine. `not`: addresses that are the app's own business.
pub fn recorder(machine: String, not: impl Fn(&str) -> bool + Send + Sync + 'static) -> Record {
    Arc::new(move |step| {
        if let Step::Left { url, .. } = &step
            && not(url)
        {
            return;
        }
        let machine = machine.clone();
        on_main(move |_| on_app(|a| a.passed(&machine, step)));
    })
}

fn find<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

fn text(headers: gate::Headers) -> Headers {
    headers.0.into_iter().map(|(k, v)| (k, String::from_utf8(v).unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect()))).collect()
}

/// What kind of thing is asked for, in the words of the screens.
fn kind(way: &Way, headers: &Headers) -> &'static str {
    match way {
        Way::Socket => return "webSocket",
        Way::Tunnel => return "tunnel",
        Way::Http => {}
    }
    let accept = find(headers, "accept").unwrap_or_default();
    match find(headers, "sec-fetch-dest") {
        Some("document") => "mainFrame",
        Some("iframe" | "frame") => "subFrame",
        Some("style") => "stylesheet",
        Some("script" | "worker" | "sharedworker" | "serviceworker" | "audioworklet" | "paintworklet") => "script",
        Some("image") => "image",
        Some("font") => "font",
        Some("object" | "embed") => "object",
        Some("audio" | "video" | "track") => "media",
        Some("report") => "cspReport",
        Some("empty") => "xhr",
        // WebKit labels only what goes to places it calls trustworthy, so elsewhere this is a guess.
        None if accept.starts_with("text/html") => "mainFrame",
        None if accept.starts_with("text/css") => "stylesheet",
        None if accept.starts_with("image/") => "image",
        None if find(headers, "x-requested-with").is_some() || find(headers, "origin").is_some() || accept.contains("json") => "xhr",
        _ => "other",
    }
}

fn bare(url: &str) -> &str {
    url.split('#').next().unwrap_or_default()
}

fn origin(url: &str) -> Option<String> {
    Url::parse(url).ok().map(|u| u.origin().ascii_serialization()).filter(|o| o != "null")
}

/// Pairs of names and values that a page told, and no more than any real request has.
fn pairs(v: &Value) -> Headers {
    let cut = |v: &Value| v.as_str().unwrap_or_default().chars().take(20_000).collect::<String>();
    v.as_array().into_iter().flatten().take(200).map(|p| (cut(&p[0]), cut(&p[1]))).collect()
}

impl App {
    /// The page that asks. The gate does not see it, so it is found by what the request says about where it comes from. 0 when it is none that is open.
    fn page_of(&self, machine: &str, profile: &str, kind: &str, url: &str, headers: &Headers) -> u64 {
        let front = self.current();
        let mut mine: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| self.tabs[i].view.is_some() && self.tabs[i].profile == profile && self.machine_of(&self.tabs[i].space) == machine)
            .collect();
        mine.sort_by_key(|&i| (Some(i) != front, i));
        let by = |fits: &dyn Fn(&str) -> bool| {
            mine.iter().find(|&&i| fits(bare(&self.tabs[i].url)) || fits(bare(&self.tabs[i].going))).map(|&i| u64::from(self.tabs[i].id))
        };
        if kind == "mainFrame"
            && let Some(id) = by(&|at| at == bare(url))
        {
            return id;
        }
        let Some(from) = find(headers, "referer").or_else(|| find(headers, "origin")) else { return 0 };
        by(&|at| at == bare(from)).or_else(|| origin(from).and_then(|o| by(&|at| origin(at).as_ref() == Some(&o)))).unwrap_or(0)
    }

    /// Something passed the gate of this machine.
    fn passed(&mut self, machine: &str, step: Step) {
        match step {
            Step::Left { id, at, profile, way, method, url, headers } => {
                let (headers, profile) = (text(headers), profile.name());
                let kind = kind(&way, &headers);
                let same = |a: &str, b: &str| Url::parse(a).ok().is_some_and(|a| Url::parse(b).is_ok_and(|b| a == b));
                let typed = self.requests.of(machine).expected().filter(|(m, u)| *m == method && same(u, &url)).map(|(_, u)| u.to_string());
                let (url, page) = match typed {
                    Some(typed) => (typed, 0),
                    None => {
                        let page = self.page_of(machine, profile, kind, &url, &headers);
                        (url, page)
                    }
                };
                let about = About { id, at: Some(at), method, url, kind: kind.into(), page, less: way == Way::Tunnel };
                self.requests.of(machine).start(&about, &headers, profile);
            }
            Step::Sent { id, body } => {
                self.requests.of(machine).sent(id, if let Kept::Whole(b) = &body { Some(b) } else { None });
            }
            Step::Ended { id, at, status, headers, error, size, body } => {
                let t = self.requests.of(machine);
                // The list was cleared in the meantime.
                if !t.live().any(|w| w.id == id) {
                    return;
                }
                if let Kept::Whole(b) = body {
                    t.answer(id, b);
                }
                let error = if error.is_empty() { String::new() } else { format!("net::{error}") };
                let how = Ending { status, error, cached: false, headers: text(headers), size: Some(size as f64) };
                self.ended(machine, &About { id, at: Some(at), ..About::default() }, &how);
            }
        }
    }

    /// A request is over. The page it came from remembers those that failed, for AI tools that look for its errors.
    fn ended(&mut self, machine: &str, d: &About, how: &Ending) {
        let t = self.requests.of(machine);
        let ours = t.live().find(|w| w.id == d.id).map(|w| w.request);
        t.end(d, how);
        let Some(r) = ours.and_then(|id| t.one(id)).filter(|r| (r.status >= 400 || !r.error.is_empty()) && r.error != "ERR_ABORTED") else { return };
        let what = if r.error.is_empty() { r.status.to_string() } else { r.error.clone() };
        let (page, text) = (r.page as u32, format!("{what} {} {}", r.method, r.url));
        if let Some(mark) = self.mark(page) {
            mark.note("failed request", &text);
        }
    }

    /// Why a gate refused something, for the requests that come to their end now.
    pub fn explain(&mut self, machine: &str, target: &str, why: &str) {
        self.requests.of(machine).explain(target, why);
    }

    /// Words of the script in a page. The page could have made them up, so they count only for that page, and only where no gate sees it better.
    pub fn told(&mut self, id: u32, words: &str, reply: Reply) {
        let Some(page) = self.acting(id) else { return reply.send("") };
        let (tab, profile, machine) = (u64::from(id), page.profile, self.machine_of(page.space));
        let gated = !self.is_local(page.space) || self.own_gate().is_some();
        let dock = &self.store.now.dock;
        let watched = dock.open && dock.pane == "net" && page.space == self.space;
        reply.send(if watched { "open" } else { "" });
        let Ok(said) = serde_json::from_str::<Value>(words) else { return };
        let good = |url: &str| url.len() < 70_000 && Url::parse(url).is_ok_and(|u| u.scheme() == "https" || (!gated && u.scheme() == "http"));
        let string = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let number = |v: &Value| TOLD | (tab & 0xff_ffff) << 39 | (v.as_u64().unwrap_or(0) & 0x7f_ffff_ffff);
        let at = |v: &Value| v.as_f64().filter(|n| n.is_finite());
        let status = |v: &Value| v.as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
        let t = self.requests.of(&machine);
        match said[0].as_str() {
            Some("start") if good(said[4].as_str().unwrap_or_default()) => {
                let id = number(&said[1]);
                let method = said[3].as_str().unwrap_or_default().chars().take(20).collect();
                t.start(&About { id, at: at(&said[2]), method, url: string(&said[4]), kind: "xhr".into(), page: tab, less: true }, &pairs(&said[6]), profile);
                match (said[7].as_str().unwrap_or_default(), said[8].as_str().unwrap_or_default()) {
                    ("", "") => {}
                    (body, "") => t.sent(id, Some(body.as_bytes())),
                    (_, lost) => t.lose(id, ["file", "binary", "large"].into_iter().find(|l| *l == lost).unwrap_or("unseen")),
                }
            }
            Some("end") => {
                let id = number(&said[1]);
                if !t.live().any(|w| w.id == id) {
                    return;
                }
                if let Some(bytes) = said[6].as_str().and_then(|b| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b).ok()) {
                    t.answer(id, bytes);
                }
                let error = if said[4] == "" { String::new() } else { format!("net::{}", string(&said[4]).chars().take(60).collect::<String>()) };
                self.ended(
                    &machine,
                    &About { id, at: at(&said[2]), ..About::default() },
                    &Ending { status: status(&said[3]), error, headers: pairs(&said[5]), ..Ending::default() },
                );
            }
            Some("seen") => {
                for e in said[1].as_array().into_iter().flatten().take(400).filter(|e| good(e[0].as_str().unwrap_or_default())) {
                    let (id, from) = (number(&json!(0)), at(&e[2]).unwrap_or(0.));
                    let about = About {
                        id,
                        at: Some(from),
                        method: "GET".into(),
                        url: string(&e[0]),
                        kind: string(&e[1]).chars().take(20).collect(),
                        page: tab,
                        less: true,
                    };
                    self.requests.of(&machine).start(&about, &[], profile);
                    let how = Ending { status: status(&e[4]), cached: e[6] == true, size: at(&e[5]), ..Ending::default() };
                    self.ended(&machine, &About { at: Some(from + at(&e[3]).unwrap_or(0.)), ..about }, &how);
                }
            }
            _ => {}
        }
    }

    fn rows(&mut self) -> (u64, Vec<Value>) {
        let machine = self.machine_of(&self.space);
        let title = |r: &Request| self.acting(r.page as u32).map_or("", |t| t.title);
        let Some(t) = self.requests.all.get(&machine) else { return (0, Vec::new()) };
        (t.rev(), t.list().map(|r| json!(r.row(&pretty(&r.url), title(r)))).collect())
    }

    /// A request as the form for Custom cURL gets it.
    pub fn draft(&self, space: &str, profile: &str, method: &str, url: &str, headers: &[(String, String)]) -> Value {
        // Those would bring back an empty answer.
        const STALE: [&str; 4] = ["if-none-match", "if-modified-since", "if-range", "range"];
        let headers: Vec<_> = kept(headers).into_iter().filter(|(k, _)| !STALE.iter().any(|s| s.eq_ignore_ascii_case(k))).collect();
        json!({
            "space": space, "place": self.machine_of(space), "profile": profile, "method": method, "url": url, "headers": headers, "body": "", "lost": "", "reply": null,
        })
    }

    /// One request from the list, with everything in it.
    fn inside(&mut self, id: u64) -> Value {
        let space = self.space.clone();
        let machine = self.machine_of(&space);
        let Some(r) = self.requests.of(&machine).one(id).cloned() else { return Value::Null };
        let f = r.full;
        let mut draft = self.draft(&space, &f.profile, &r.method, &f.url, &f.headers);
        (draft["body"], draft["lost"]) = (json!(f.body), json!(f.lost));
        if let Some(bytes) = f.reply {
            // What a page told has been unpacked already.
            let bytes = if r.less { bytes } else { unpacked(bytes, &f.answers) };
            draft["reply"] = self.requests.curl.answer(Came { bytes, url: &f.url, status: r.status, word: "", headers: &f.answers, ms: r.ms, to: "" });
        }
        json!({ "draft": draft, "sent": f.headers, "got": f.answers })
    }

    pub fn act_on_request(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        match kind {
            "net" if d["machine"] == true => {
                let (rev, name) = (self.rows().0, self.machine_of(&self.space));
                let Some(machine) = self.reach(&name) else { return Some(Ok(Some(json!({ "rev": rev, "list": null, "machine": null })))) };
                let reply = self.reply.take()?;
                let id = self.hold(reply);
                WORK.spawn(async move {
                    #[cfg(windows)]
                    let all = if name == crate::saved::HERE { Some(facts::own_connections(&engine::sockets())) } else { connections(&*machine).await.ok() };
                    #[cfg(not(windows))]
                    let all = connections(&*machine).await.ok();
                    on_main(move |_| on_app(|a| a.give(id, &json!({ "rev": rev, "list": null, "machine": all }))));
                });
            }
            "net" => {
                let (rev, rows) = self.rows();
                let list = if d["rev"].as_u64() == Some(rev) { Value::Null } else { json!(rows) };
                return Some(Ok(Some(json!({ "rev": rev, "list": list }))));
            }
            "netClear" => {
                let name = self.machine_of(&self.space);
                self.requests.of(&name).clear();
            }
            "netOne" => return Some(Ok(Some(self.inside(d.as_u64().unwrap_or(0))))),
            _ => return self.act_on_curl(kind, d),
        }
        Some(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use super::{Requests, kind, origin, pairs};
    use gate::record::Way;
    use serde_json::json;

    #[test]
    fn says_what_kind_of_thing_was_asked_for() {
        let of = |k: &str, v: &str| kind(&Way::Http, &vec![(k.into(), v.into())]);
        assert_eq!(
            ["document", "iframe", "style", "empty", "video", "manifest"].map(|d| of("Sec-Fetch-Dest", d)),
            ["mainFrame", "subFrame", "stylesheet", "xhr", "media", "other"]
        );
        assert_eq!((of("Accept", "text/html,x"), of("Origin", "http://a"), of("X", "")), ("mainFrame", "xhr", "other"));
        assert_eq!((kind(&Way::Socket, &vec![]), kind(&Way::Tunnel, &vec![])), ("webSocket", "tunnel"));
    }

    #[test]
    fn a_page_cannot_tell_more_than_there_can_be() {
        assert_eq!(pairs(&json!([["a", "b"], ["c"], 5])), [("a", "b"), ("c", ""), ("", "")].map(|(a, b)| (a.to_string(), b.to_string())));
        assert_eq!(pairs(&json!(vec![["a", "b"]; 1000])).len(), 200);
        assert_eq!((origin("http://localhost:3000/a#b").as_deref(), origin("about:blank"), origin("")), (Some("http://localhost:3000"), None, None));
    }

    #[test]
    fn the_scripts_know_the_same_word() {
        let r = Requests::default();
        let (with, without) = (r.teller(true).unwrap(), r.teller(false).unwrap());
        let key = with.between.split("addEventListener('").nth(1).unwrap().split('\'').next().unwrap();
        assert!(key.len() > 20 && with.inside.contains(key) && without.inside.contains(key) && !with.between.contains("THE KEY"));
        assert!(with.inside.contains("PLAIN = false") && without.inside.contains("PLAIN = true"));
    }
}
