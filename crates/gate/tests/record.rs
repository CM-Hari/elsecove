//! What the person can look at afterwards is what really passed.
mod common;
use common::*;
use gate::{
    Asker, Body, Profile, Proxy, Request,
    record::{Kept, Step},
};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Steps = Arc<Mutex<Vec<Step>>>;

async fn world() -> (World, Proxy, Steps) {
    let steps = Steps::default();
    let to = steps.clone();
    let w = World::with(&[3000, 3001], move |s| s.record = Some(Arc::new(move |step| to.lock().unwrap().push(step))));
    let proxy = w.proxy(Profile::Dev).await;
    (w, proxy, steps)
}

fn ended(steps: &Steps) -> usize {
    steps.lock().unwrap().iter().filter(|s| matches!(s, Step::Ended { .. })).count()
}

/// The steps in short: what left, what was sent, and how it ended.
async fn told(steps: &Steps, ends: usize) -> Vec<String> {
    soon("the end of a request", || ended(steps) >= ends).await;
    let text = |k: Kept| match k {
        Kept::Whole(b) => format!("{:?}", String::from_utf8_lossy(&b)),
        Kept::Not => "not kept".into(),
    };
    let mut first = None;
    std::mem::take(&mut *steps.lock().unwrap())
        .into_iter()
        .map(|s| match s {
            Step::Left { at, way, method, url, .. } => {
                assert!(at > 1.7e12 && *first.get_or_insert(at) <= at);
                format!("{way:?} {method} {url}")
            }
            Step::Sent { body, .. } => format!("sent {}", text(body)),
            Step::Ended { at, status, error, size, body, .. } => {
                assert!(first.is_none_or(|f| at >= f));
                format!("{status} {error} {size} {}", text(body))
            }
        })
        .collect()
}

#[tokio::test]
async fn keeps_requests_whole() {
    let (w, proxy, steps) = world().await;
    w.far.app(3000, |ask| if ask.body.is_empty() { ok("hello") } else { ok(&format!("got {}", ask.text())) });
    let mut client = Client::new(&proxy).await;
    client.ask(&format!("GET http://localhost:3000/a?b=1 HTTP/1.1\r\nHost: localhost:3000\r\nProxy-Authorization: Basic c2VjcmV0\r\nx-own-pass: no\r\nCookie: a=1\r\n{LABEL}\r\n")).await;
    {
        let steps = steps.lock().unwrap();
        let Some(Step::Left { headers, profile, .. }) = steps.first() else { panic!("nothing left") };
        let names: Vec<_> = headers.0.iter().map(|h| h.0.to_lowercase()).collect();
        assert_eq!((names, *profile), (vec!["host".into(), "cookie".into(), "sec-fetch-site".into()], Profile::Dev), "never what is only meant for the gate");
    }
    client.ask(&format!("POST http://localhost:3000/form HTTP/1.1\r\nHost: localhost:3000\r\nContent-Length: 3\r\n{LABEL}\r\nx=1")).await;
    assert_eq!(
        told(&steps, 2).await,
        ["Http GET http://localhost:3000/a?b=1", "200  5 \"hello\"", "Http POST http://localhost:3000/form", "sent \"x=1\"", "200  7 \"got x=1\""]
    );
}

#[tokio::test]
async fn says_how_it_ended() {
    let (w, proxy, steps) = world().await;
    // It answers with less than it promised, and on the other port it never answers.
    w.far.raw(3000, |mut wire| async move {
        let _ = take(&mut wire, &mut Vec::new(), false).await;
        let _ = wire.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhalf").await;
    });
    w.far.raw(3001, |mut wire| async move { while wire.read(&mut [0; 100]).await.is_ok_and(|n| n > 0) {} });
    let mut client = Client::new(&proxy).await;
    client.say(&format!("GET http://localhost:3000/ HTTP/1.1\r\nHost: localhost:3000\r\n{LABEL}\r\n")).await;
    client.rest().await;
    assert_eq!(told(&steps, 1).await, ["Http GET http://localhost:3000/", "200 ERR_CONTENT_LENGTH_MISMATCH 4 not kept"]);

    let mut client = Client::new(&proxy).await;
    client.say(&format!("GET http://localhost:3001/ HTTP/1.1\r\nHost: localhost:3001\r\n{LABEL}\r\n")).await;
    soon("the request", || !steps.lock().unwrap().is_empty()).await;
    drop(client);
    assert_eq!(told(&steps, 1).await, ["Http GET http://localhost:3001/", "0 ERR_ABORTED 0 not kept"]);

    let mut client = Client::new(&proxy).await;
    assert_eq!(client.ask("GET http://localhost:4000/ HTTP/1.1\r\nHost: localhost:4000\r\n\r\n").await.status(), 403);
    assert!(told(&steps, 1).await[1].starts_with("403 "), "a refusal is an answer of the gate");
}

#[tokio::test]
async fn keeps_no_more_than_it_should() {
    let (w, proxy, steps) = world().await;
    w.far.app(3000, |_| ok(&"x".repeat(5_000_001)));
    let mut client = Client::new(&proxy).await;
    client.ask(&format!("GET http://localhost:3000/ HTTP/1.1\r\nHost: localhost:3000\r\n{LABEL}\r\n")).await;
    assert_eq!(told(&steps, 1).await[1], "200  5000001 not kept");
}

#[tokio::test]
async fn knows_only_the_place_of_what_is_closed() {
    let (w, proxy, steps) = world().await;
    w.far.echo(3000, "");
    w.far.raw(443, |mut wire| async move {
        let _ = wire.read(&mut [0; 9]).await;
        let _ = wire.write_all(b"secret").await;
    });
    let mut client = Client::new(&proxy).await;
    client.say("GET http://lo--localhost.invalid:3000/live HTTP/1.1\r\nHost: lo--localhost.invalid:3000\r\nOrigin: http://localhost:3000\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: x\r\n\r\n").await;
    client.hears("first;").await;
    assert_eq!(told(&steps, 1).await, ["Socket GET ws://localhost:3000/live", "101  0 \"\""]);

    let mut client = Client::new(&proxy).await;
    client.say("CONNECT example.com:443 HTTP/1.1\r\nHost: x\r\n\r\n").await;
    client.hears("200 OK\r\n\r\n").await;
    client.say("hello").await;
    client.hears("secret").await;
    drop(client);
    assert_eq!(told(&steps, 1).await, ["Tunnel CONNECT https://example.com:443/", "0  6 not kept"]);

    let mut client = Client::new(&proxy).await;
    client.say("CONNECT nowhere.example:443 HTTP/1.1\r\nHost: x\r\n\r\n").await;
    assert_eq!(told(&steps, 1).await[1], "0 ERR_TUNNEL_CONNECTION_FAILED 0 not kept");
}

/// The app puts the encryption on. Here it puts nothing on, so that the test can read along.
#[tokio::test]
async fn an_https_request_you_wrote_goes_out_as_it_is() {
    let (w, _proxy, steps) = world().await;
    w.far.app(443, |_| ok("yes"));
    let request = || Request {
        method: "POST".into(),
        url: "https://example.com/a?b".into(),
        headers: headers(&[("X-Two", "2"), ("cookie", "a=1"), ("X-One", "1")]),
        body: Body::whole("hi"),
    };
    let reply = w
        .gate
        .carry_sealed(
            &Asker::new(Profile::Web),
            request(),
            Box::new(|wire, host| {
                Box::pin(async move {
                    assert_eq!(host, "example.com");
                    Ok(wire)
                })
            }),
        )
        .await
        .unwrap();
    assert_eq!((reply.status, reply.body.all(10).await.unwrap()), (200, b"yes".to_vec()));
    let sent: Vec<_> = w.far.last().headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    assert_eq!(sent, ["Host: example.com", "X-Two: 2", "cookie: a=1", "X-One: 1", "Content-Length: 2", "Connection: keep-alive"]);
    assert_eq!(told(&steps, 1).await, ["Http POST https://example.com/a?b", "sent \"hi\"", "200  3 \"yes\""]);

    let no = w
        .gate
        .carry_sealed(
            &Asker::new(Profile::Web),
            request(),
            Box::new(|_, _| Box::pin(async { Err(base::machine::Fault::new(base::machine::Kind::Other, "no")) })),
        )
        .await;
    assert!(no.is_err());
    assert_eq!(told(&steps, 1).await[1..], ["sent \"hi\"", "0 ERR_CERT_INVALID 0 not kept"]);
}
