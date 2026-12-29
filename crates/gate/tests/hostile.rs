//! Pages, programs and servers that break the rules on purpose. None of them may freeze the proxy, fill its memory or be understood in two ways.
mod common;
use common::{Client, LABEL, Message, World, ok, soon, within};
use gate::Profile;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LINE: &str = "GET http://localhost:3000/ HTTP/1.1\r\n";

/// The status and the end of the connection, after sending exactly this.
async fn sent(text: &str) -> u16 {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let proxy = world.proxy(Profile::Dev).await;
    let mut client = Client::new(&proxy).await;
    client.say(text).await;
    let all = client.rest().await;
    assert!(world.far.seen() == 0, "the server got something out of {text:?}");
    assert_eq!(all.matches("HTTP/1.1 ").count(), 1, "one answer, and then the end: {all}");
    Message::read(&all).unwrap().status()
}

#[tokio::test]
async fn requests_that_can_be_read_in_two_ways() {
    let h = format!("Host: x\r\n{LABEL}");
    for lines in [
        "Content-Length: 3\r\nTransfer-Encoding: chunked\r\n",
        "Transfer-Encoding: chunked\r\nContent-Length: 3\r\n",
        "Content-Length: 3\r\nContent-Length: 4\r\n",
        "Content-Length: 3\r\nContent-Length: 3\r\n",
        "Content-Length: 3, 3\r\n",
        "Content-Length: +3\r\n",
        "Content-Length: 0x3\r\n",
        "Content-Length: -1\r\n",
        "Content-Length:\r\n",
        "Content-Length: 99999999999999999999999\r\n",
        "Transfer-Encoding: gzip, chunked\r\n",
        "Transfer-Encoding: chunked, chunked\r\n",
        "Transfer-Encoding: xchunked\r\n",
        "Transfer-Encoding: chunked\r\nTransfer-Encoding: identity\r\n",
        "Transfer-Encoding : chunked\r\n",
        " Transfer-Encoding: chunked\r\n",
        "A: b\r\n c: d\r\n",
        "Host: y\r\n",
        "A: b\rC: d\r\n",
        "A: b\nC: d\r\n",
        "A: b\u{0}\r\n",
        "A b\r\n",
        ": b\r\n",
        "A(b): c\r\n",
    ] {
        assert_eq!(sent(&format!("{LINE}{h}{lines}\r\nabcGET http://localhost:3000/smuggled HTTP/1.1\r\n{h}\r\n")).await, 400, "{lines:?}");
    }
    for text in [
        format!("GET http://localhost:3000/ HTTP/1.1\n{}\n", h.replace("\r\n", "\n")),
        format!("GET  http://localhost:3000/ HTTP/1.1\r\n{h}\r\n"),
        format!("GET http://localhost:3000/ HTTP/2.0\r\n{h}\r\n"),
        format!("GET http://localhost:3000/ HTTP/1.1 \r\n{h}\r\n"),
        format!("GET http://localhost:3000/a b HTTP/1.1\r\n{h}\r\n"),
        format!("GET http://localhost:3000/\u{e9} HTTP/1.1\r\n{h}\r\n"),
        format!("G@T http://localhost:3000/ HTTP/1.1\r\n{h}\r\n"),
        format!("{LINE}{LABEL}\r\n"),
        "\u{16}\u{3}\u{1}\u{2}\u{0}\r\n\r\n".into(),
        "PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".into(),
    ] {
        assert_eq!(sent(&text).await, 400, "{text:?}");
    }
}

#[tokio::test]
async fn bodies_that_make_no_sense() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let proxy = world.proxy(Profile::Dev).await;
    for body in ["zz\r\nabc\r\n0\r\n\r\n", "3\r\nabcd\r\n0\r\n\r\n", "3\nabc\n0\n\n", "-3\r\nabc\r\n0\r\n\r\n", "fffffffffffffffff\r\nabc"] {
        let mut client = Client::new(&proxy).await;
        client.say(&format!("POST http://localhost:3000/ HTTP/1.1\r\nHost: x\r\n{LABEL}Transfer-Encoding: chunked\r\n\r\n{body}")).await;
        let all = client.rest().await;
        assert!(all.starts_with("HTTP/1.1 400 "), "{body:?}: {all}");
    }
    assert_eq!(world.far.seen(), 0, "no server takes half a body for a whole one");
    // Broken off half-way.
    let mut client = Client::new(&proxy).await;
    client.say(&format!("POST http://localhost:3000/ HTTP/1.1\r\nHost: x\r\n{LABEL}Content-Length: 10\r\n\r\nabc")).await;
    client.wire.shutdown().await.unwrap();
    assert_eq!(client.rest().await, "");
    soon("the server's side is closed", || world.far.open.load(Ordering::SeqCst) == 0).await;
    assert_eq!(world.far.seen(), 0);
}

#[tokio::test]
async fn headers_without_end() {
    let long = "x".repeat(1000);
    let fits = format!("{LINE}Host: x\r\n{LABEL}{}\r\n", format!("Cookie: {long}\r\n").repeat(120));
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let proxy = world.proxy(Profile::Dev).await;
    assert_eq!(Client::new(&proxy).await.ask(&fits).await.status(), 200, "large cookies are ordinary");
    assert_eq!(sent(&format!("{LINE}Host: x\r\n{}", format!("A: {long}\r\n").repeat(200))).await, 431);
    assert_eq!(sent(&format!("{LINE}Host: x\r\n{LABEL}{}\r\n", "A: b\r\n".repeat(3000))).await, 431);
    assert_eq!(sent(&format!("GET http://localhost:3000/{}", "x".repeat(300_000))).await, 431);
    // And one that never stops, never waits and never listens.
    let mut client = Client::new(&proxy).await;
    client.say(LINE).await;
    let line = format!("A: {long}\r\n").repeat(100);
    within(async { while client.wire.write_all(line.as_bytes()).await.is_ok() {} }).await;
}

#[tokio::test]
async fn slow_headers_have_an_end() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let proxy = world.proxy(Profile::Dev).await;
    let (mut drip, mut silent, mut good) = (Client::new(&proxy).await, Client::new(&proxy).await, Client::new(&proxy).await);
    drip.say(&LINE[..10]).await;
    assert_eq!(good.ask(&format!("{LINE}Host: x\r\n{LABEL}\r\n")).await.status(), 200);
    tokio::time::sleep(Duration::from_millis(100)).await;
    // From here on the minutes pass at once.
    tokio::time::pause();
    for byte in LINE[10..15].chars() {
        tokio::time::advance(Duration::from_secs(11)).await;
        drip.say(&byte.to_string()).await;
    }
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::time::resume();
    let all = drip.rest().await;
    assert!(all.starts_with("HTTP/1.1 408 Request Timeout\r\n"), "a byte now and then does not keep it open: {all}");
    assert_eq!((silent.rest().await, good.rest().await), (String::new(), String::new()), "nothing to say to those who said nothing");
}

/// What a page gets from a server that says this and then hangs up.
async fn from_server(says: &'static str) -> String {
    let world = World::new(&[3000]);
    world.far.raw(3000, move |mut wire| async move {
        let _ = wire.read(&mut [0; 4096]).await;
        let _ = wire.write_all(&common::bytes(says)).await;
    });
    let proxy = world.proxy(Profile::Dev).await;
    let mut client = Client::new(&proxy).await;
    client.say(&format!("{LINE}Host: x\r\n{LABEL}Connection: close\r\n\r\n")).await;
    let all = client.rest().await;
    soon("nothing is open", || world.gate.stats().active() == 0 && world.far.open.load(Ordering::SeqCst) == 0).await;
    all
}

#[tokio::test]
async fn servers_that_break_the_rules() {
    for says in [
        "",
        "HTTP/1.1 200 OK\r\nContent-Le",
        "hello",
        "SSH-2.0-OpenSSH_9.9\r\n",
        "HTTP/1.1 200 OK\nContent-Length: 0\n\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
        "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nab",
        "HTTP/1.1 200 OK\r\nA: b\rC: d\r\n\r\n",
        "HTTP/1.1 99 Low\r\n\r\n",
        "HTTP/1.1 100 Continue\r\n\r\n",
        "HTTP/1.1 101 Go\r\nUpgrade: websocket\r\n\r\n",
    ] {
        let all = from_server(says).await;
        assert!(all.starts_with("HTTP/1.1 502 Bad Gateway\r\n"), "{says:?}: {all}");
    }
}

#[tokio::test]
async fn an_answer_that_breaks_off_does_not_look_complete() {
    let all = from_server("HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc").await;
    assert!(all.contains("Content-Length: 10\r\n") && all.ends_with("\r\n\r\nabc"), "{all}");
    for says in ["HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n", "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\nzz\r\n"]
    {
        let all = from_server(says).await;
        assert!(all.ends_with("\r\n\r\n3\r\nabc\r\n"), "without the last part: {all}");
    }
    let all = from_server("HTTP/1.1 200 OK\r\n\r\nto the end").await;
    assert!(all.ends_with("a\r\nto the end\r\n0\r\n\r\n"), "{all}");
}

#[tokio::test]
async fn a_server_that_never_stops_talking() {
    let world = World::new(&[3000, 3001, 3002]);
    for (port, first, again) in [(3000, "HTTP/1.1 200 OK\r\n", "A: b\r\n"), (3001, "", "HTTP/1.1 103 Early Hints\r\nA: b\r\n\r\n"), (3002, "", "x")] {
        world.far.raw(port, move |mut wire| async move {
            let _ = wire.read(&mut [0; 4096]).await;
            let _ = wire.write_all(first.as_bytes()).await;
            let more = again.repeat(1000);
            while wire.write_all(more.as_bytes()).await.is_ok() {}
        });
    }
    let proxy = world.proxy(Profile::Dev).await;
    for port in [3000, 3001, 3002] {
        let got = Client::new(&proxy).await.ask(&format!("GET http://localhost:{port}/ HTTP/1.1\r\nHost: x\r\n{LABEL}\r\n")).await;
        assert_eq!(got.status(), 502, "{port}");
    }
    soon("nothing is open", || world.far.open.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn a_page_that_does_not_read_does_not_fill_the_memory() {
    let world = World::new(&[3000]);
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = sent.clone();
    world.far.raw(3000, move |mut wire| {
        let count = count.clone();
        async move {
            let _ = wire.read(&mut [0; 4096]).await;
            let _ = wire.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000000\r\n\r\n").await;
            let part = vec![b'x'; 65536];
            while wire.write_all(&part).await.is_ok() {
                count.fetch_add(part.len(), Ordering::SeqCst);
            }
        }
    });
    let proxy = world.proxy(Profile::Dev).await;
    let mut client = Client::new(&proxy).await;
    client.say(&format!("{LINE}Host: x\r\n{LABEL}\r\n")).await;
    // Until nothing moves any more.
    let mut last = usize::MAX;
    while last != sent.load(Ordering::SeqCst) || last == 0 {
        last = sent.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(last < 8_000_000, "{last} bytes are on their way to somebody who does not read them");
}

#[tokio::test]
async fn many_connections_that_say_nothing_do_not_stop_the_others() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let proxy = world.proxy(Profile::Dev).await;
    let mut idle = Vec::new();
    for i in 0..150 {
        let mut client = Client::new(&proxy).await;
        if i % 2 == 0 {
            client.say("GET http://loc").await;
        }
        idle.push(client);
        tokio::task::yield_now().await;
    }
    assert_eq!(Client::new(&proxy).await.ask(&format!("{LINE}Host: x\r\n{LABEL}\r\n")).await.status(), 200);
}
