//! Pages you have been to, kept per space, with the icons of their sites. They stay on this computer.
use crate::private;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

const MAX: usize = 1500;
const DAY: f64 = 864e5;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Entry {
    n: u32,
    at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    spaces: IndexMap<String, IndexMap<String, Entry>>,
    icons: IndexMap<String, String>,
}

pub struct History {
    file: PathBuf,
    all: Kept,
    changed: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub at: f64,
    pub n: u32,
}

/// Some sites check for robots first, on a page of their own whose address holds a one-time token. The page you asked for belongs in your history. That one does not.
fn is_check(title: &str) -> bool {
    ["Just a moment", "Just a moment...", "Just a moment…"].contains(&title)
}

fn plain(url: &str) -> String {
    let Some(mut u) = url.contains("__cf_chl_").then(|| Url::parse(url).ok()).flatten() else { return url.into() };
    let rest: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| !k.starts_with("__cf_chl_")).map(|(k, v)| (k.into(), v.into())).collect();
    u.set_query(None);
    if !rest.is_empty() {
        u.query_pairs_mut().extend_pairs(rest);
    }
    u.into()
}

/// The first `n` UTF-16 units, as JavaScript counts them.
pub fn cut(text: &str, n: usize) -> String {
    let mut left = n;
    text.chars().take_while(|c| left.checked_sub(c.len_utf16()).map(|l| left = l).is_some()).collect()
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64)
}

fn host(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    Some(u.port().map_or_else(|| u.host_str().unwrap_or_default().to_string(), |p| format!("{}:{p}", u.host_str().unwrap_or_default())))
}

impl History {
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("history.json");
        let mut all: Kept = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // From before the robot checks were left out.
        for pages in all.spaces.values_mut() {
            for (url, mut e) in std::mem::take(pages) {
                e.title = e.title.filter(|t| !is_check(t));
                let old = pages.entry(plain(&url)).or_default();
                *old = Entry { n: old.n + e.n, at: old.at.max(e.at), title: old.title.take().or(e.title) };
            }
        }
        Self { file, all, changed: false }
    }

    pub fn flush(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let new = self.file.with_extension("json.new");
        let _ = fs::remove_file(&new);
        let written = serde_json::to_vec(&self.all).map_err(std::io::Error::from).and_then(|bytes| {
            private::create(&new)?.write_all(&bytes)?;
            fs::rename(&new, &self.file)
        });
        if let Err(e) = written {
            eprintln!("The history could not be saved: {e}");
        }
    }

    pub fn visit(&mut self, space: &str, url: &str, title: &str, at: f64) {
        if !(url.starts_with("http:") || url.starts_with("https:")) || url.encode_utf16().count() > 2000 {
            return;
        }
        let pages = self.all.spaces.entry(space.into()).or_default();
        let e = pages.entry(plain(url)).or_default();
        (e.n, e.at) = (e.n + 1, at);
        if !title.is_empty() {
            e.title = Some(cut(title, 200));
        }
        if pages.len() > MAX {
            let mut ages: Vec<f64> = pages.values().map(|e| e.at).collect();
            ages.sort_by(f64::total_cmp);
            let (oldest, mut left) = (ages[99], 100);
            pages.retain(|_, e| {
                let go = left > 0 && e.at <= oldest;
                left -= usize::from(go);
                !go
            });
        }
        self.changed = true;
    }

    pub fn name(&mut self, space: &str, url: &str, title: &str) {
        let Some(e) = self.all.spaces.get_mut(space).and_then(|s| s.get_mut(&plain(url))) else { return };
        if !title.is_empty() && !is_check(title) && e.title.as_deref() != Some(title) {
            e.title = Some(cut(title, 200));
            self.changed = true;
        }
    }

    fn list(&self, space: &str) -> Vec<Page> {
        let page = |(url, e): (&String, &Entry)| Page { url: url.clone(), title: e.title.clone().unwrap_or_default(), at: e.at, n: e.n };
        self.all.spaces.get(space).into_iter().flatten().map(page).collect()
    }

    pub fn recent(&self, space: &str, most: usize) -> Vec<Page> {
        let mut all = self.list(space);
        all.sort_by(|a, b| b.at.total_cmp(&a.at));
        let mut seen = std::collections::HashSet::new();
        all.retain(|p| seen.insert(if p.title.is_empty() { p.url.clone() } else { p.title.clone() }));
        all.truncate(most);
        all
    }

    /// Every typed word has to appear. Matches at the start of the site name count most, then how often and how lately.
    pub fn find(&self, space: &str, text: &str, most: usize, now: f64) -> Vec<Page> {
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some(first) = words.first() else { return Vec::new() };
        let mut found: Vec<(f64, Page)> = self
            .list(space)
            .into_iter()
            .filter_map(|p| {
                let site = p.url.strip_prefix("https://").or_else(|| p.url.strip_prefix("http://")).unwrap_or(&p.url);
                let (site, title) = (site.strip_prefix("www.").unwrap_or(site).to_lowercase(), p.title.to_lowercase());
                if !words.iter().all(|w| site.contains(w) || title.contains(w)) {
                    return None;
                }
                let start = if site.starts_with(first) {
                    6.
                } else if title.starts_with(first) {
                    3.
                } else {
                    0.
                };
                let score = start + f64::from(1 + p.n).log2() + 3. / (1. + (now - p.at) / DAY) - site.encode_utf16().count() as f64 / 200.;
                Some((score, p))
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().take(most).map(|f| f.1).collect()
    }

    pub fn icon(&self, url: &str) -> String {
        host(url).and_then(|h| self.all.icons.get(&h).cloned()).unwrap_or_default()
    }

    pub fn set_icon(&mut self, url: &str, data: &str) {
        let Some(host) = host(url).filter(|h| self.all.icons.get(h).is_none_or(|d| d != data)) else { return };
        self.all.icons.shift_remove(&host);
        self.all.icons.insert(host, data.into());
        if self.all.icons.len() > 200 {
            self.all.icons.shift_remove_index(0);
        }
        self.changed = true;
    }

    pub fn clear(&mut self, space: &str) {
        self.all.spaces.shift_remove(space);
        self.changed = true;
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn answers_like_the_original() {
        let gold: Value = serde_json::from_str(include_str!("../golden/history.json")).unwrap();
        let s = |v: &Value| v.as_str().unwrap().to_string();
        let mut h = History::open(Path::new("/nowhere"));
        for v in gold["steps"].as_array().unwrap() {
            h.visit(&s(&v["space"]), &s(&v["url"]), &s(&v["title"]), v["at"].as_f64().unwrap());
        }
        for n in gold["names"].as_array().unwrap() {
            h.name(&s(&n[0]), &s(&n[1]), &s(&n[2]));
        }
        // 1 and 1.0 are the same number for JavaScript.
        let same = |ours: Value, theirs: &Value, what: &str| assert_eq!(ours.to_string().replace(".0", ""), theirs.to_string(), "{what}");
        for (space, pages) in gold["recent"].as_object().unwrap() {
            same(json!(h.recent(space, 6)), pages, space);
        }
        for f in gold["find"].as_array().unwrap() {
            same(json!(h.find("This Mac", &s(&f["q"]), 5, gold["now"].as_f64().unwrap())), &f["got"], &s(&f["q"]));
        }
        let read: Kept = serde_json::from_value(gold["kept"].clone()).unwrap();
        assert_eq!(json!(read.spaces).to_string(), json!(h.all.spaces).to_string());
    }

    #[test]
    fn forgets_the_oldest_and_keeps_icons_by_site() {
        let mut h = History::open(Path::new("/nowhere"));
        for i in 0..=MAX {
            h.visit("a", &format!("https://x.example/{i}"), "", i as f64);
        }
        assert_eq!(h.list("a").len(), MAX - 99);
        assert!(h.list("a").iter().all(|p| p.at >= 100.));
        h.set_icon("http://localhost:3000/x", "data:1");
        assert_eq!((h.icon("http://localhost:3000/"), h.icon("http://localhost:4000/")), ("data:1".into(), String::new()));
    }
}
