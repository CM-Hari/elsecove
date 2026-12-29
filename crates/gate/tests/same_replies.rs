//! Sends the requests that the original proxy was given, and compares what the server saw, what came back and what was reported.
mod common;
use base::machine::Kind;
use common::{Client, Message, World};
use gate::{MARK, Profile, What};
use serde_json::{Value, json};

/// How a message is cut up on a connection is each proxy's own business. So is the mark, and the original has neither it nor Vary.
fn plain(it: Option<Message>) -> Value {
    let Some(mut it) = it else { return Value::Null };
    it.headers.retain(|(k, _)| !["connection", "transfer-encoding", "content-length", MARK].iter().any(|h| h.eq_ignore_ascii_case(k)));
    json!([it.first, it.headers, it.text()])
}

#[tokio::test]
async fn replies() {
    let saved = |name| std::fs::read_to_string(format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let rows: Vec<Value> = serde_json::from_str(&saved("replies.json")).unwrap();
    let names: Vec<Value> = serde_json::from_str(&saved("decide.json")).unwrap();
    let world = World::new(&[3000, 3001, 3002, 3003]);
    for (name, found) in names[0].as_object().unwrap() {
        let found: Vec<&str> = found.as_array().unwrap().iter().filter_map(Value::as_str).collect();
        world.far.name(name, &found);
    }
    let answers = rows[0].clone();
    for port in [80, 8080, 3000] {
        let answers = answers.clone();
        world.far.app(port, move |ask| {
            let (method, path) = ask.first.split_once(' ').unwrap();
            let all = answers[path.split(' ').next().unwrap()].as_str().or(answers["other"].as_str()).unwrap();
            let heads = if all.starts_with("HTTP/1.1 103") { 2 } else { 1 };
            let head = all.match_indices("\r\n\r\n").nth(heads - 1).map_or(0, |(i, _)| i + 4);
            if method == "HEAD" { &all[..head] } else { all }.to_owned()
        });
    }
    world.far.fault(3002, Kind::Down, "SSH connection lost");
    world.far.fault(3003, Kind::Timeout, "the server did not answer in time & \"gave up\"");
    let (dev, web) = (world.proxy(Profile::Dev).await, world.proxy(Profile::Web).await);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for row in &rows[1..] {
        let [profile, ask, saw, came, told] = [0, 1, 2, 3, 4].map(|i| &row[i]);
        let ask = ask.as_str().unwrap();
        world.far.saw.lock().unwrap().clear();
        world.events.lock().unwrap().clear();
        let proxy = if profile == "dev" { &dev } else { &web };
        let mut client = Client::new(proxy).await;
        let (first, rest) = ask.split_once("\r\n").unwrap();
        client.say(&format!("{first}\r\nConnection: close\r\n{rest}")).await;
        let got = plain(Message::read(&client.rest().await));
        let was = plain(world.far.saw.lock().unwrap().last().cloned());
        let events: Vec<Value> = std::mem::take(&mut *world.events.lock().unwrap())
            .into_iter()
            .map(|e| {
                let what = match e.what {
                    What::Http => "http",
                    What::Tunnel => "tunnel",
                    What::Blocked => "blocked",
                    What::Failed => "failed",
                };
                json!({ "kind": what, "target": e.target, "why": e.why, "port": e.port })
            })
            .collect();
        assert!(!got.is_null() && Message::read(came.as_str().unwrap()).is_some(), "no answer to {ask:?}");
        for (what, got, want) in [
            ("came back", got, plain(Message::read(came.as_str().unwrap()))),
            ("the server saw", was, plain(saw.as_str().and_then(Message::read))),
            ("was reported", json!(events), told.clone()),
        ] {
            n += 1;
            if got != want {
                wrong.push(format!("{profile} {ask:?}\n  {what}: {got}\n  the original:  {want}"));
            }
        }
    }
    println!("{n} compared");
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong[..wrong.len().min(30)].join("\n"));
}
