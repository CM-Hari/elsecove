//! Compares every rule with the answers the original gave. `tests/golden/make.mjs` writes those down.
use base::machine::{Fault, Kind, Later};
use gate::address::{classify, closeness, is_local_name, is_loopback_host, plain, short};
use gate::policy::{Facts, Profile, Resolve, decide, page_may_call};
use gate::web::Address;
use serde_json::{Value, json};
use std::{collections::HashSet, net::IpAddr, sync::Arc};

fn saved(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Lists what differs, because one difference seldom comes alone.
fn compare(rows: impl IntoIterator<Item = (String, Value, Value)>) {
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (what, got, want) in rows {
        n += 1;
        if got != want {
            wrong.push(format!("{what}: {got}, the original says {want}"));
        }
    }
    println!("{n} compared");
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}

#[test]
fn addresses() {
    compare(saved("addresses.json").iter().map(|r| {
        let ip = r[0].as_str().unwrap();
        let short = if r[2].is_null() { Value::Null } else { json!(short(ip)) };
        (format!("{ip:?}"), json!([ip, plain(ip), short, classify(ip).name(), closeness(ip)]), r.clone())
    }));
}

#[test]
fn names() {
    compare(saved("names.json").iter().map(|r| {
        let name = r[0].as_str().unwrap();
        (format!("{name:?}"), json!([name, is_local_name(name), is_loopback_host(name)]), r.clone())
    }));
}

#[test]
fn web_addresses() {
    // Stricter on purpose: a file never counts as a page of a host, not even as one of localhost.
    let (files, rest): (Vec<Value>, Vec<Value>) = saved("urls.json").into_iter().partition(|r| r[0].as_str().unwrap().starts_with("file:"));
    assert!(files.iter().all(|r| Address::parse(r[0].as_str().unwrap()).is_none_or(|a| a.host.is_empty())));
    compare(rest.iter().map(|r| {
        let url = r[0].as_str().unwrap();
        let mut want = r.clone();
        let web = matches!(r[1].as_str(), Some("http" | "https" | "ws" | "wss" | "ftp"));
        if let Some(path) = want.get_mut(4).filter(|_| !web) {
            *path = Value::Null; // nothing is ever sent there, only the host counts
        }
        let got = match Address::parse(url) {
            Some(a) => json!([url, a.scheme, a.host, a.port.map_or(String::new(), |p| p.to_string()), if web { json!(a.path) } else { Value::Null }]),
            None => json!([url, null]),
        };
        (format!("{url:?}"), got, want)
    }));
}

#[test]
fn which_page_is_asking() {
    compare(saved("pages.json").iter().map(|r| {
        let get = |i: usize| r[i].as_str().map(str::to_owned);
        let facts = Facts { method: get(0).unwrap(), site: get(1), mode: get(2), dest: get(3), origin: get(4), referer: get(5) };
        (format!("{facts:?}"), json!(page_may_call(&facts)), r[6].clone())
    }));
}

struct Saved {
    answers: Value,
    own: Option<Arc<HashSet<IpAddr>>>,
}

impl Resolve for Saved {
    fn lookup<'a>(&'a self, name: &'a str) -> Later<'a, Result<Vec<String>, Fault>> {
        let found = self.answers[name].as_array().map(|l| l.iter().map(|a| a.as_str().unwrap().to_owned()).collect());
        Box::pin(async move { Ok(found.unwrap_or_default()) })
    }
    fn own(&self) -> Option<Arc<HashSet<IpAddr>>> {
        self.own.clone()
    }
}

#[tokio::test]
async fn what_may_be_reached() {
    let all = saved("decide.json");
    let own: HashSet<IpAddr> = all[1].as_array().unwrap().iter().map(|a| a.as_str().unwrap().parse().unwrap()).collect();
    let grants: Vec<u64> = all[2].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    let mut rows = Vec::new();
    for r in &all[3..] {
        let profile = if r[0] == "dev" { Profile::Dev } else { Profile::Web };
        let names = Saved { answers: all[0].clone(), own: (r[1] == "known").then(|| Arc::new(own.clone())) };
        let port = r[3].as_u64().unwrap() as u16;
        let got = match decide(profile, r[2].as_str().unwrap(), port, |p| grants.contains(&u64::from(p)), &names, "THE APP").await {
            Ok(p) => json!({ "ok": { "host": p.host, "port": p.port, "local": p.local } }),
            Err(Fault { kind: Kind::Blocked(port), words }) => json!({ "code": "BLOCKED", "port": port, "why": words }),
            Err(Fault { words, .. }) => json!({ "code": "ENOTFOUND", "port": null, "why": words }),
        };
        rows.push((format!("{} {} {} {}", r[0], r[1], r[2], r[3]), got, r[4].clone()));
    }
    compare(rows);
}
