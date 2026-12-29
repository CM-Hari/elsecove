//! What goes in and out, compared with what the original keeps after the same steps.
mod help;
use facts::traffic::{About, Call, Ending, Headers, SERVICES, Traffic, connections, parse_connections, target};
use help::{Pretend, compare, json, saved, unhex};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// Headers as the original has them: an object, with a list where one comes more than once.
fn headers(v: &Value) -> Headers {
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    let each = |(k, v): (&String, &Value)| match v {
        Value::Array(list) => list.iter().map(|x| (k.clone(), text(x))).collect::<Vec<_>>(),
        one => vec![(k.clone(), text(one))],
    };
    v.as_object().into_iter().flatten().flat_map(each).collect()
}

fn bytes(v: &Value) -> Option<Vec<u8>> {
    let once = v["hex"].as_str().map(unhex).or_else(|| Some(v["text"].as_str()?.as_bytes().to_vec()))?;
    Some(once.repeat(v["times"].as_u64().unwrap_or(1) as usize))
}

fn short(text: &str) -> String {
    let n = text.encode_utf16().count();
    if n > 200 { format!("{n} long") } else { text.into() }
}

/// Takes the same steps as the original did, and tells what is kept in the same form.
fn run(steps: &Value) -> Value {
    let clock = Arc::new(AtomicU64::new(1_798_362_000_000));
    let read = clock.clone();
    let mut t = Traffic::new("Example").with_clock(move || read.load(Ordering::Relaxed) as f64);
    let mut places = Vec::<String>::new();
    for step in steps.as_array().unwrap() {
        clock.fetch_add(7, Ordering::Relaxed);
        let (d, x) = (&step[1], &step[2]);
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let about = || About {
            id: d["id"].as_u64().unwrap(),
            at: d["at"].as_f64(),
            method: text(&d["method"]),
            url: text(&d["url"]),
            kind: text(&d["kind"]),
            page: d["page"].as_u64().unwrap(),
            less: false,
        };
        match step[0].as_str().unwrap() {
            "wait" => drop(clock.fetch_add(d.as_u64().unwrap(), Ordering::Relaxed)),
            "payload" => {
                let parts: Vec<_> = d["parts"].as_array().unwrap().iter().map(bytes).collect();
                t.payload(d["id"].as_u64().unwrap(), d["url"].as_str().unwrap(), &parts.iter().map(Option::as_deref).collect::<Vec<_>>());
            }
            "start" => t.start(&about(), &headers(&x["headers"]), x["profile"].as_str().unwrap_or("web")),
            "end" => t.end(
                &about(),
                &Ending {
                    status: x["status"].as_u64().unwrap() as u16,
                    error: text(&x["error"]),
                    cached: x["cached"] == true,
                    headers: headers(&x["headers"]),
                    size: None,
                },
            ),
            "reply" => {
                let call = Call {
                    page: d["page"].as_u64().unwrap(),
                    url: text(&d["url"]),
                    method: text(&d["method"]),
                    body: d["body"].as_str().map(Into::into),
                    at: d["at"].as_f64().unwrap(),
                };
                t.reply(&call, bytes(x).unwrap());
            }
            "explain" => {
                places.push(text(d));
                t.explain(text(d), text(x));
            }
            "expect" => t.expect(text(d), text(x)),
            "clear" => t.clear(),
            other => panic!("{other}"),
        }
    }
    for r in t.list() {
        assert_eq!(t.one(r.id), Some(r));
        assert!(!format!("{r:?}").contains("login="), "what is inside a request must not get into a log");
    }
    let mut told: Vec<_> = Vec::new();
    for p in places {
        if let Some(why) = t.told(&p).filter(|_| !told.iter().any(|v: &Value| v[0] == p.as_str())) {
            told.push(json!([p, why.why, why.at]));
        }
    }
    json!({
        "rev": t.rev(),
        "list": t.list().map(|r| json(r.row(&r.url, &format!("page {}", r.page)))).collect::<Vec<_>>(),
        "full": t.list().map(|r| &r.full).map(|f| json!([short(&f.url), f.profile, f.headers, short(&f.body), f.lost, f.answers, f.reply.as_ref().map(Vec::len)])).collect::<Vec<_>>(),
        "live": t.live().map(|w| json!([w.id, w.request, w.page, w.url])).collect::<Vec<_>>(),
        "told": told,
        "mine": t.expected().map(|(method, url)| json!([method, url])),
    })
}

#[test]
fn keeps_the_same_requests() {
    compare("traffic", saved("traffic.json").iter().map(|r| (r[0].to_string().chars().take(3000).collect(), run(&r[0]), r[1].clone())));
}

#[test]
fn finds_the_same_place_for_an_address() {
    // "xn--a" stands for no name at all. Node takes it as it is, `url` follows the standard and says that this is no address.
    let (broken, rows): (Vec<_>, Vec<_>) = saved("targets.json").into_iter().partition(|r| r[0].as_str().unwrap().contains("xn--a"));
    compare("targets", rows.iter().map(|r| (r[0].as_str().unwrap().into(), json!(target(r[0].as_str().unwrap())), r[1].clone())));
    assert_eq!((broken.len(), broken.iter().all(|r| target(r[0].as_str().unwrap()).is_empty())), (4, true));
}

#[test]
fn reads_the_same_connections() {
    compare(
        "connections",
        saved("connections.json").iter().map(|r| (r[0].as_str().unwrap().into(), json(parse_connections(r[0].as_str().unwrap())), r[1].clone())),
    );
    assert!(SERVICES.is_sorted_by_key(|(port, _)| port));
}

#[tokio::test]
async fn asks_a_machine() {
    let mut rows = Vec::new();
    for r in saved("connections-asked.json") {
        let got = match connections(&Pretend::says(r[0].as_str().unwrap())).await {
            Ok(c) => json!({ "got": c }),
            Err(fault) => json!({ "error": fault.words }),
        };
        rows.push((r[0].as_str().unwrap().into(), got, r[1].clone()));
    }
    compare("connections over a connection", rows);
}

/// What the screens read as `net().list[]` and `net().machine`.
#[test]
fn is_written_the_way_the_screens_read_it() {
    let mut t = Traffic::new("Example");
    let about = About { id: 9, at: Some(1000.0), method: "GET".into(), url: "http://localhost:3000/".into(), kind: "xhr".into(), page: 2, less: false };
    t.start(&about, &[("Cookie".into(), "login=made-up".into())], "dev");
    let row = |t: &Traffic| serde_json::to_string(&t.list().next().unwrap().row("localhost:3000", "Shop")).unwrap();
    assert_eq!(
        row(&t),
        r#"{"id":1,"at":1000,"method":"GET","url":"http://localhost:3000/","type":"xhr","status":0,"error":"","why":"","ms":null,"size":null,"cached":false,"mine":false,"got":false,"shown":"localhost:3000","tab":"Shop"}"#
    );
    let all = serde_json::to_string(&parse_connections("ss\nLISTEN 0 1 0.0.0.0:22 x\nESTAB 0 0 10.0.0.4:22 192.0.2.1:5\n==\n")).unwrap();
    assert_eq!(
        all,
        r#"{"ports":[{"port":22,"name":"","open":true,"service":"SSH"}],"live":[{"way":"in","port":22,"peer":"192.0.2.1","name":"","waiting":false,"count":1,"service":"SSH"}]}"#
    );
}

#[test]
fn stays_quick_with_a_server_gone_wild() {
    let many: String = (0..150_000).map(|i| format!("ESTAB 0 0 10.0.0.4:{} 192.0.{}.{}:{i}\n", i % 60000 + 1, i / 256 % 256, i % 256)).collect();
    for text in [format!("ss\n{many}"), format!("lsof\n{}", "c\\x41\nn*:1->[%%:2\nTST=\n".repeat(300_000)), format!("ss\n{}", " ".repeat(8_000_000))] {
        let began = std::time::Instant::now();
        parse_connections(&text);
        println!("{} bytes: {:?}", text.len(), began.elapsed());
        assert!(began.elapsed().as_secs() < 20);
    }
}

/// What the gate and a page's script tell comes in this way.
#[test]
fn takes_payloads_and_answers_by_number() {
    let mut t = Traffic::new("Example").with_clock(|| 5000.0);
    let about = |id| About { id, at: Some(1000.0), method: "POST".into(), url: "https://a.example/x".into(), kind: "xhr".into(), page: 1, less: true };
    t.start(&about(1), &[], "web");
    t.start(&about(2), &[], "web");
    t.sent(1, Some(b"a=1"));
    t.sent(2, None);
    t.answer(1, b"yes".to_vec());
    t.end(&about(1), &Ending { status: 200, size: Some(3.0), ..Ending::default() });
    t.answer(1, b"too late".to_vec());
    let r = t.one(1).unwrap();
    assert_eq!((r.full.body.as_str(), r.full.lost, r.full.reply.as_deref(), r.size, r.less), ("a=1", "", Some(&b"yes"[..]), Some(3.0), true));
    assert_eq!(t.one(2).unwrap().full.lost, "large");
    assert!(json(r.row("", ""))["less"] == true);
}
