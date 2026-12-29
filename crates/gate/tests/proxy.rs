//! The proxy as the engine uses it: one connection, many requests, and tunnels.
mod common;
use common::{Client, LABEL, Message, World, ok, soon, within};
use gate::{MARK, Profile, Proxy};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn get(url: &str) -> String {
    format!("GET {url} HTTP/1.1\r\nHost: x\r\n{LABEL}\r\n")
}

async fn world() -> (World, Proxy) {
    let world = World::new(&[3000, 443]);
    world.far.app(3000, |ask| ok(&format!("app {}", ask.first)));
    world.far.app(80, |ask| ok(&format!("site {}", ask.first)));
    let proxy = world.proxy(Profile::Dev).await;
    (world, proxy)
}

#[tokio::test]
async fn only_connections_of_our_own_are_served() {
    let (world, _) = world().await;
    let asked: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let hears = asked.clone();
    let shut = Proxy::start(world.gate.clone(), Profile::Dev, move |from| {
        hears.lock().unwrap().push(from);
        false
    });
    let shut = shut.await.unwrap();
    let mut client = Client::new(&shut).await;
    client.say(&get("http://localhost:3000/")).await;
    assert_eq!(client.rest().await, "", "not even a refusal, because it is nobody's business what this is");
    assert_eq!(*asked.lock().unwrap(), [client.wire.local_addr().unwrap()]);
    let crash = Proxy::start(world.gate.clone(), Profile::Dev, |_| panic!("on purpose")).await.unwrap();
    let mut client = Client::new(&crash).await;
    client.say(&get("http://localhost:3000/")).await;
    assert_eq!(client.rest().await, "");
    assert!(world.told().is_empty() && world.far.dials().is_empty());
}

#[tokio::test]
async fn nothing_is_read_before_the_answer_and_nobody_else_waits_for_it() {
    let (world, _) = world().await;
    let (say, hear) = mpsc::channel::<bool>();
    let (hear, n) = (Mutex::new(hear), AtomicUsize::new(0));
    // The first connection waits for an answer, the others get theirs at once.
    let proxy =
        Proxy::start(world.gate.clone(), Profile::Dev, move |_| n.fetch_add(1, Ordering::SeqCst) > 0 || hear.lock().unwrap().recv().unwrap()).await.unwrap();
    let mut slow = Client::new(&proxy).await;
    slow.say(&get("http://localhost:3000/slow")).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut quick = Client::new(&proxy).await;
    assert_eq!(quick.ask(&get("http://localhost:3000/quick")).await.text(), "app GET /quick HTTP/1.1");
    assert_eq!(world.far.seen(), 1);
    say.send(true).unwrap();
    assert_eq!(slow.answer().await.unwrap().text(), "app GET /slow HTTP/1.1");
}

#[tokio::test]
async fn one_connection_can_ask_for_many_hosts_and_each_is_checked() {
    let (world, proxy) = world().await;
    let mut client = Client::new(&proxy).await;
    for (ask, status, text) in [
        (get("http://localhost:3000/a"), 200, "app GET /a HTTP/1.1"),
        (get("http://example.com/b"), 200, "site GET /b HTTP/1.1"),
        (get("http://localhost:4000/c"), 403, "Blocked: port 4000 on the server is not allowed yet\n"),
        (
            "GET http://localhost:3000/d HTTP/1.1\r\nHost: x\r\nSec-Fetch-Site: cross-site\r\n\r\n".into(),
            403,
            "Blocked: a public page tried to call your dev server\n",
        ),
        (get("http://10.0.0.1/e"), 403, "Blocked: 10.0.0.1 is a private address (10.0.0.1)\n"),
        (get("http://app.localhost:3000/f"), 200, "app GET /f HTTP/1.1"),
        (get("http://[::1]:3000/g"), 200, "app GET /g HTTP/1.1"),
    ] {
        let got = client.ask(&ask).await;
        assert_eq!((got.status(), got.text().as_str(), got.all(MARK)), (status, text, vec![world.gate.mark(Profile::Dev)]), "{ask}");
    }
    assert_eq!(world.far.dials(), ["localhost:3000", "93.184.216.34:80", "::1:3000"], "connections to the same place are used again");
}

#[tokio::test]
async fn the_port_says_which_profile_asks() {
    let (world, dev) = world().await;
    let web = world.proxy(Profile::Web).await;
    assert_ne!(dev.port(), web.port());
    let got = Client::new(&web).await.ask(&get("http://localhost:3000/")).await;
    assert_eq!((got.status(), got.text()), (403, "Blocked: the Web profile cannot reach the server's localhost\n".into()));
    assert_eq!(got.get(MARK), Some(world.gate.mark(Profile::Web)));
    // The two never share a connection to a website either.
    for proxy in [&dev, &web, &dev, &web] {
        assert_eq!(Client::new(proxy).await.ask(&get("http://example.com/")).await.status(), 200);
    }
    assert_eq!(world.far.dials().len(), 2);
}

#[tokio::test]
async fn events_arrive_when_they_are_sent() {
    let (world, proxy) = world().await;
    let more = Arc::new(tokio::sync::Notify::new());
    let go = more.clone();
    world.far.raw(3000, move |mut wire| {
        let go = go.clone();
        async move {
            let _ = wire.read(&mut [0; 4096]).await;
            wire.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n9\r\ndata: 1\n\n\r\n").await.unwrap();
            go.notified().await;
            wire.write_all(b"9\r\ndata: 2\n\n\r\n").await.unwrap();
            go.notified().await;
            wire.write_all(b"0\r\n\r\n").await.unwrap();
        }
    });
    let mut client = Client::new(&proxy).await;
    client.say(&get("http://localhost:3000/events")).await;
    client.hears("data: 1\n\n").await;
    more.notify_one();
    client.hears("data: 2\n\n").await;
    assert_eq!(world.gate.stats().active(), 1);
    more.notify_one();
    client.hears("0\r\n\r\n").await;
    assert_eq!(client.ask(&get("http://example.com/after")).await.text(), "site GET /after HTTP/1.1", "the connection goes on");
    soon("nothing is open", || world.gate.stats().active() == 0).await;
}

#[tokio::test]
async fn when_the_page_leaves_the_server_hears_of_it() {
    let (world, proxy) = world().await;
    world.far.raw(3000, |mut wire| async move {
        let _ = wire.read(&mut [0; 4096]).await;
        let _ = wire.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n").await;
        while matches!(wire.read(&mut [0; 4096]).await, Ok(1..)) {}
    });
    world.far.raw(80, |mut wire| async move { while matches!(wire.read(&mut [0; 4096]).await, Ok(1..)) {} });
    for url in ["http://localhost:3000/", "http://example.com/never"] {
        let mut client = Client::new(&proxy).await;
        client.say(&get(url)).await;
        soon("it is open", || world.far.open.load(Ordering::SeqCst) == 1).await;
        drop(client);
        soon("it is closed", || world.far.open.load(Ordering::SeqCst) == 0 && world.gate.stats().active() == 0).await;
    }
}

#[tokio::test]
async fn when_the_proxy_goes_everything_ends() {
    let (world, proxy) = world().await;
    world.far.echo(3000, "");
    let port = proxy.port();
    let mut client = Client::new(&proxy).await;
    client.say(&format!("GET ws://localhost:3000/ HTTP/1.1\r\nHost: x\r\n{LABEL}Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n")).await;
    client.hears("first;").await;
    drop(proxy);
    client.rest().await;
    soon("the server's side is closed", || world.far.open.load(Ordering::SeqCst) == 0).await;
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn large_bodies_go_both_ways() {
    let (world, proxy) = world().await;
    world.far.app(3000, |ask| ok(&ask.text()));
    let body: String = (0..3_000_000).map(|i| char::from(b'a' + (i % 23) as u8)).collect();
    let mut client = Client::new(&proxy).await;
    let post = |lines: &str, body: &str| format!("POST http://localhost:3000/up HTTP/1.1\r\nHost: x\r\n{LABEL}{lines}\r\n\r\n{body}");
    let got = client.ask(&post(&format!("Content-Length: {}", body.len()), &body)).await;
    assert!(got.text() == body && world.far.last().get("content-length") == Some("3000000"));
    let parts: String = body.as_bytes().chunks(70_000).map(|c| format!("{:x}\r\n{}\r\n", c.len(), String::from_utf8_lossy(c))).collect();
    let got = client.ask(&post("Transfer-Encoding: chunked", &format!("{parts}0\r\n\r\n"))).await;
    assert!(got.text() == body && world.far.last().get("transfer-encoding") == Some("chunked"));
    let got = client.ask(&post("Content-Length: 2\r\nExpect: 100-continue", "ab")).await;
    assert_eq!(got.first, "HTTP/1.1 100 Continue");
    assert_eq!(client.answer().await.unwrap().text(), "ab");
}

#[tokio::test]
async fn a_body_nobody_wanted_does_not_spoil_the_next_request() {
    let (_world, proxy) = world().await;
    let mut client = Client::new(&proxy).await;
    let big = "x".repeat(500_000);
    let got = client.ask(&format!("POST http://localhost:4000/ HTTP/1.1\r\nHost: x\r\n{LABEL}Content-Length: 500000\r\n\r\n{big}")).await;
    assert_eq!(got.status(), 403);
    assert_eq!(client.ask(&get("http://localhost:3000/next")).await.text(), "app GET /next HTTP/1.1");
}

#[tokio::test]
async fn several_requests_sent_at_once_are_answered_in_order() {
    let (_world, proxy) = world().await;
    let mut client = Client::new(&proxy).await;
    client.say(&["1", "2", "3"].map(|n| get(&format!("http://localhost:3000/{n}"))).concat()).await;
    for n in ["1", "2", "3"] {
        assert_eq!(client.answer().await.unwrap().text(), format!("app GET /{n} HTTP/1.1"));
    }
}

#[tokio::test]
async fn a_request_for_the_last_time() {
    let (_world, proxy) = world().await;
    for (line, more) in [("HTTP/1.1", "Connection: close\r\n"), ("HTTP/1.0", ""), ("HTTP/1.1", "Proxy-Connection: close\r\n")] {
        let mut client = Client::new(&proxy).await;
        client.say(&format!("GET http://localhost:3000/ {line}\r\nHost: x\r\n{LABEL}{more}\r\n")).await;
        let all = client.rest().await;
        let got = Message::read(&all).unwrap();
        assert_eq!((got.status(), got.get("connection")), (200, Some("close")), "{all}");
    }
}

#[tokio::test]
async fn an_encrypted_tunnel_is_passed_on_untouched() {
    let (world, proxy) = world().await;
    world.far.raw(443, |wire| async move {
        let (mut from, mut to) = tokio::io::split(wire);
        let _ = tokio::io::copy(&mut from, &mut to).await;
    });
    for host in ["example.com:443", "shop.localhost:443", "EXAMPLE.com:443"] {
        let mut client = Client::new(&proxy).await;
        client.say(&format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n\r\n")).await;
        client.hears("HTTP/1.1 200 OK\r\n\r\n").await;
        let sent = "\u{16}\u{3}\u{1} not really \u{ff}\r\n\r\nGET / HTTP/1.1";
        client.say(sent).await;
        client.hears(sent).await;
        client.wire.shutdown().await.unwrap();
        assert_eq!(client.rest().await, "");
    }
    assert_eq!(world.far.dials(), ["93.184.216.34:443", "localhost:443", "93.184.216.34:443"]);
    assert_eq!(world.told(), ["Tunnel example.com:443", "Tunnel shop.localhost:443", "Tunnel EXAMPLE.com:443"]);
    soon("nothing is open", || world.gate.stats().active() == 0).await;
}

#[tokio::test]
async fn tunnels_that_may_not_be() {
    let (world, proxy) = world().await;
    for (host, status) in [
        ("10.0.0.1:443", 403),
        ("169.254.169.254:443", 403),
        ("198.41.0.4:443", 403),
        ("none.example:443", 502),
        ("example.com:444", 502),
        ("example.com", 400),
        ("example.com:", 400),
        (":443", 400),
        ("example.com:99999", 400),
        ("example.com:+443", 400),
        ("exa/mple.com:443", 400),
        ("user@example.com:443", 400),
        ("http://example.com:443", 400),
    ] {
        let mut client = Client::new(&proxy).await;
        client.say(&format!("CONNECT {host} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
        let all = client.rest().await;
        let got = Message::read(&all).unwrap();
        assert_eq!((got.status(), got.get(MARK)), (status, Some(world.gate.mark(Profile::Dev))), "{host}: {all}");
    }
    let mut client = Client::new(&proxy).await;
    client.say("CONNECT example.com:443 HTTP/1.1\r\nHost: x\r\nContent-Length: 1\r\n\r\na").await;
    assert_eq!(Message::read(&client.rest().await).unwrap().status(), 400);
    // Encrypted, to a port on the server that is not allowed.
    let mut client = Client::new(&proxy).await;
    client.say("CONNECT localhost:4000 HTTP/1.1\r\nHost: x\r\n\r\n\u{16}\u{3}\u{1}").await;
    assert_eq!(client.rest().await, "HTTP/1.1 200 OK\r\n\r\n");
    assert_eq!(world.told().last().unwrap(), "Blocked localhost:4000 port 4000 on the server is not allowed yet");
    assert_eq!(world.far.dials(), ["93.184.216.34:444"]);
}

#[tokio::test]
async fn ordinary_requests_inside_a_tunnel_get_the_same_checks() {
    let (world, proxy) = world().await;
    let mark = world.gate.mark(Profile::Dev);
    let mut client = Client::new(&proxy).await;
    client.say("CONNECT localhost:3000 HTTP/1.1\r\nHost: localhost:3000\r\n\r\n").await;
    client.hears("HTTP/1.1 200 OK\r\n\r\n").await;
    let inside = |path: &str, lines: &str| format!("GET {path} HTTP/1.1\r\nHost: localhost:3000\r\n{lines}Proxy-Authorization: x\r\nTE: y\r\n\r\n");
    let got = client.ask(&inside("/a", LABEL)).await;
    assert_eq!((got.text().as_str(), got.get(MARK)), ("app GET /a HTTP/1.1", Some(mark)));
    assert!(world.far.last().get("te").is_none() && world.far.last().get("proxy-authorization").is_none());
    let got = client.ask(&inside("/b", "Sec-Fetch-Site: cross-site\r\n")).await;
    assert_eq!((got.status(), got.get(MARK)), (403, Some(mark)));
    world.grants.forbid(3000);
    let got = client.ask(&inside("/c", "Sec-Fetch-Site: none\r\nSec-Fetch-Dest: document\r\n")).await;
    assert!(got.status() == 403 && got.text().contains("<p>port 3000 on the server is not allowed yet</p>"));
    assert_eq!(
        world.told(),
        [
            "Http localhost:3000",
            "Blocked localhost:3000 a public page tried to call your dev server",
            "Blocked localhost:3000 port 3000 on the server is not allowed yet"
        ]
    );
    // A tunnel is to one place, whatever the request inside it says.
    let mut client = Client::new(&proxy).await;
    client.say("CONNECT example.com:80 HTTP/1.1\r\nHost: x\r\n\r\n").await;
    client.hears("HTTP/1.1 200 OK\r\n\r\n").await;
    assert_eq!(client.ask(&get("/d")).await.text(), "site GET /d HTTP/1.1");
    assert_eq!(client.ask(&get("http://localhost:3000/")).await.status(), 400);
    assert_eq!(client.rest().await, "");
}

#[tokio::test]
async fn connections_are_used_again_and_replaced_when_the_server_dropped_them() {
    let (world, proxy) = world().await;
    let mut client = Client::new(&proxy).await;
    for _ in 0..5 {
        client.ask(&get("http://localhost:3000/")).await;
    }
    assert_eq!(world.far.dials().len(), 1);
    // This one hangs up on every second request, without a word.
    let n = Arc::new(AtomicUsize::new(0));
    world.far.app(80, move |_| if n.fetch_add(1, Ordering::SeqCst) % 2 == 1 { String::new() } else { ok("site") });
    for _ in 0..6 {
        assert_eq!(client.ask(&get("http://example.com/")).await.text(), "site", "asking again is safe without a body");
    }
    let post = format!("POST http://example.com/ HTTP/1.1\r\nHost: x\r\n{LABEL}Content-Length: 1\r\n\r\na");
    let before = world.far.seen();
    assert_eq!(client.ask(&post).await.status(), 502);
    assert_eq!(world.far.seen(), before + 1, "a form must not be sent twice");
}

#[tokio::test]
async fn a_hundred_at_once_and_no_more() {
    let (world, proxy) = world().await;
    let all = Arc::new(tokio::sync::Barrier::new(100));
    world.far.raw(3000, move |mut wire| {
        let all = all.clone();
        async move {
            let mut held = Vec::new();
            while common::take(&mut wire, &mut held, false).await.is_some() {
                all.wait().await; // nobody is answered before a hundred are here
                wire.write_all(ok("done").as_bytes()).await.unwrap();
            }
        }
    });
    let mut asks = Vec::new();
    for _ in 0..300 {
        // One after the other, because the system only lets 128 wait at the door.
        let mut client = Client::new(&proxy).await;
        tokio::task::yield_now().await;
        asks.push(tokio::spawn(async move { client.ask(&get("http://localhost:3000/")).await.text() }));
    }
    for ask in asks {
        assert_eq!(within(ask).await.unwrap(), "done");
    }
    assert!(world.far.dials().len() <= 100, "{}", world.far.dials().len());
    assert!(world.gate.stats().peak() >= 100);
    soon("nothing is open", || world.gate.stats().active() == 0).await;
}
