//! WebSockets, by whatever way and name they come in, and the script that gives them their name.
mod common;
use common::{Client, LABEL, Message, World, ok, soon};
use gate::{MARK, Profile};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;

const GO: &str = "Connection: keep-alive, Upgrade\r\nUpgrade: WebSocket\r\nSec-WebSocket-Key: k\r\nSec-WebSocket-Version: 13\r\n";
const PAGE: &str = "Origin: http://localhost:3000\r\n";
/// What the engine writes about a page and the other name of its server.
const APART: &str = "Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: websocket\r\nSec-Fetch-Dest: websocket\r\n";

/// The two ways in, for a host and a port: an ordinary request, and one inside a tunnel.
fn ways(place: &str, lines: &str) -> [(String, String); 2] {
    let ask = |target: &str| format!("GET {target} HTTP/1.1\r\nHost: {place}\r\n{GO}{lines}\r\n");
    [(String::new(), ask(&format!("ws://{place}/live?a=b"))), (format!("CONNECT {place} HTTP/1.1\r\nHost: {place}\r\n\r\n"), ask("/live?a=b"))]
}

async fn open(client: &mut Client, connect: &str, ask: &str) {
    if !connect.is_empty() {
        client.say(connect).await;
        client.hears("HTTP/1.1 200 OK\r\n\r\n").await;
    }
    client.say(ask).await;
}

#[tokio::test]
async fn sockets_open_both_ways_and_carry_everything() {
    let world = World::new(&[3000]);
    world.far.echo(3000, "Sec-WebSocket-Accept: a\r\nX-Own-Mark: b\r\n");
    let proxy = world.proxy(Profile::Dev).await;
    for place in ["shop.localhost:3000", "localhost:3000", "127.0.0.1:3000", "[::1]:3000", "lo--localhost.invalid:3000"] {
        for (connect, ask) in ways(place, PAGE) {
            let mut client = Client::new(&proxy).await;
            // The first words come together with the request.
            open(&mut client, &connect, &format!("{ask}early;")).await;
            client.hears("first;early;").await;
            for n in 0..20 {
                let part = format!("{n}\u{0}\u{ff}\r\n").repeat(3000);
                client.say(&part).await;
                client.hears(&part).await;
            }
            client.wire.shutdown().await.unwrap();
            assert_eq!(client.rest().await, "", "{place}");
            let saw = world.far.last();
            assert_eq!(
                (saw.first.as_str(), saw.all("upgrade"), saw.all("connection")),
                ("GET /live?a=b HTTP/1.1", vec!["websocket"], vec!["Upgrade"]),
                "{place}"
            );
        }
    }
    assert_eq!(world.told().iter().filter(|e| e.starts_with("Tunnel ")).count(), 10);
    soon("nothing is open", || world.gate.stats().active() == 0 && world.far.open.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn the_answer_to_a_socket_is_cleaned_and_marked() {
    let world = World::new(&[3000]);
    world.far.echo(3000, "Sec-WebSocket-Accept: a\r\nSec-WebSocket-Protocol: chat\r\nX-Own-Mark: b\r\nKeep-Alive: 5\r\nSet-Cookie: a=b\r\n");
    let proxy = world.proxy(Profile::Dev).await;
    let mut client = Client::new(&proxy).await;
    let got = client.ask(&ways("shop.localhost:3000", PAGE)[0].1).await;
    let headers: Vec<(&str, &str)> = got.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mark = world.gate.mark(Profile::Dev);
    // This name is an ordinary one, so the engine keeps its cookies itself.
    let want = [
        ("Sec-WebSocket-Accept", "a"),
        ("Sec-WebSocket-Protocol", "chat"),
        ("Set-Cookie", "a=b"),
        ("Upgrade", "websocket"),
        ("Connection", "Upgrade"),
        (MARK, mark),
    ];
    assert_eq!((got.first.as_str(), headers), ("HTTP/1.1 101 Go", want.to_vec()));
}

#[tokio::test]
async fn a_strange_page_opens_no_socket() {
    let world = World::new(&[3000, 443, 80]);
    for port in [3000, 443, 80] {
        world.far.echo(port, "");
    }
    let proxy = world.proxy(Profile::Dev).await;
    for place in [
        "localhost:3000",
        "shop.localhost:3000",
        "lo--localhost.invalid:3000",
        "lo--127-0-0-1.invalid:3000",
        "lo--v6.invalid:3000",
        "localhost:443",
        "lo--localhost.invalid:443",
        "localhost:80",
    ] {
        for lines in [
            "",
            "Origin: null\r\n",
            "Origin: https://evil.example\r\n",
            "Origin: https://evil.example\r\nSec-Fetch-Site: cross-site\r\n",
            "Origin: http://localhost.evil.example\r\n",
        ] {
            for (connect, ask) in ways(place, lines) {
                let mut client = Client::new(&proxy).await;
                open(&mut client, &connect, &ask).await;
                let got = client.answer().await.unwrap();
                assert_eq!((got.status(), got.text().as_str()), (403, "Blocked: a public page tried to open a socket to your dev server\n"), "{place} {lines}");
            }
        }
    }
    assert!(world.far.dials().is_empty());
    // To websites a page may go, as in any browser.
    let mut client = Client::new(&proxy).await;
    client.say(&ways("example.com:80", "Origin: https://other.example\r\n")[0].1).await;
    client.hears("first;").await;
}

#[tokio::test]
async fn under_the_other_name_only_the_origin_counts() {
    let world = World::new(&[3000]);
    world.far.echo(3000, "");
    let proxy = world.proxy(Profile::Dev).await;
    // The engine finds the page and the other name to be strangers, and the page is still at home.
    let mut client = Client::new(&proxy).await;
    client.say(&ways("lo--localhost.invalid:3000", &format!("{APART}{PAGE}"))[0].1).await;
    client.hears("first;").await;
    // No label can stand in for an origin, and no page address either.
    for lines in [
        "Sec-Fetch-Site: none\r\n",
        LABEL,
        "Referer: http://localhost:3000/\r\n",
        "Origin: null\r\nReferer: http://localhost:3000/\r\n",
        "Origin: http://localhost:3000\r\nOrigin: https://evil.example\r\n",
    ] {
        let got = Client::new(&proxy).await.ask(&ways("lo--localhost.invalid:3000", lines)[0].1).await;
        assert_eq!(got.status(), 403, "{lines}");
    }
    // Another app on the same server is at home too, as it is for the real name.
    let mut client = Client::new(&proxy).await;
    client.say(&ways("lo--localhost.invalid:3000", "Origin: http://127.0.0.1:8080\r\n")[0].1).await;
    client.hears("first;").await;
}

#[tokio::test]
async fn the_server_sees_the_name_the_page_used() {
    let world = World::new(&[3000, 80]);
    let proxy = world.proxy(Profile::Dev).await;
    for (place, host, dialled) in [
        ("lo--localhost.invalid:3000", "localhost:3000", "localhost:3000"),
        ("lo--127-0-0-1.invalid:3000", "127.0.0.1:3000", "127.0.0.1:3000"),
        ("lo--127-1-2-3.invalid:3000", "127.1.2.3:3000", "127.1.2.3:3000"),
        ("lo--v6.invalid:3000", "[::1]:3000", "::1:3000"),
        ("lo--localhost.invalid:80", "localhost", "localhost:80"),
        ("shop.localhost:3000", "shop.localhost:3000", "localhost:3000"),
    ] {
        for (connect, ask) in ways(place, PAGE) {
            for port in [3000, 80] {
                world.far.echo(port, "");
            }
            world.far.dialled.lock().unwrap().clear();
            let mut client = Client::new(&proxy).await;
            open(&mut client, &connect, &ask).await;
            client.hears("first;").await;
            let saw = world.far.last();
            assert_eq!((saw.all("host"), saw.all("origin")), (vec![host], vec!["http://localhost:3000"]), "{place}");
            assert_eq!(world.far.dials(), [dialled]);
        }
    }
    assert!(world.told().iter().all(|e| !e.contains("invalid")), "people see the name they know");
}

#[tokio::test]
async fn the_other_name_is_for_sockets_only() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("secret"));
    let proxy = world.proxy(Profile::Dev).await;
    for name in ["lo--localhost.invalid", "lo--127-0-0-1.invalid", "lo--v6.invalid", "LO--LOCALHOST.INVALID"] {
        for lines in [
            LABEL,
            "Sec-Fetch-Site: none\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n",
            "Origin: http://localhost:3000\r\nUpgrade: h2c\r\nConnection: Upgrade\r\n",
            "Origin: http://localhost:3000\r\nUpgrade: websocket\r\n",
        ] {
            let ask = |target: String| format!("GET {target} HTTP/1.1\r\nHost: x\r\n{lines}\r\n");
            for (connect, ask) in
                [(String::new(), ask(format!("http://{name}:3000/"))), (format!("CONNECT {name}:3000 HTTP/1.1\r\nHost: x\r\n\r\n"), ask("/".into()))]
            {
                let mut client = Client::new(&proxy).await;
                open(&mut client, &connect, &ask).await;
                let got = client.answer().await.unwrap();
                assert!(got.status() == 403 && got.text().contains("this name is only for WebSockets"), "{name} {lines} {}", got.text());
            }
        }
        // Encrypted, which is what wss:// to localhost would be.
        let mut client = Client::new(&proxy).await;
        client.say(&format!("CONNECT {name}:3000 HTTP/1.1\r\nHost: x\r\n\r\n\u{16}\u{3}\u{1}")).await;
        assert_eq!(client.rest().await, "HTTP/1.1 200 OK\r\n\r\n");
    }
    assert!(world.far.dials().is_empty());
    // Names that only look like one of these lead nowhere.
    for name in ["lo--10-0-0-1.invalid", "lo--example-com.invalid", "lo--.invalid", "x.lo--localhost.invalid"] {
        let got = Client::new(&proxy).await.ask(&ways(&format!("{name}:3000"), PAGE)[0].1).await;
        assert_eq!((got.status(), got.text()), (502, format!("This page could not open: the server cannot find {name}\n")));
    }
    let web = world.proxy(Profile::Web).await;
    let got = Client::new(&web).await.ask(&ways("lo--localhost.invalid:3000", PAGE)[0].1).await;
    assert_eq!((got.status(), got.text()), (403, "Blocked: the Web profile cannot reach the server's localhost\n".into()));
}

type Jar = Arc<Mutex<Vec<(Option<String>, String, Vec<String>)>>>;

#[tokio::test]
async fn cookies_of_the_real_name() {
    let (jar, asked): (Jar, Jar) = Default::default();
    let (puts, hears) = (jar.clone(), asked.clone());
    let world = World::with(&[3000], |setup| {
        setup.cookies = Box::new(move |asker, address| {
            hears.lock().unwrap().push((asker.origin, address.clone(), vec![]));
            Box::pin(async move {
                tokio::task::yield_now().await;
                match address.split('/').next_back() {
                    Some("none") => None,
                    Some("bad") => Some("a=b\r\nHost: evil".into()),
                    _ => Some("session=1; name=\u{e9}".into()),
                }
            })
        });
        setup.set_cookies = Box::new(move |asker, address, cookies| puts.lock().unwrap().push((asker.origin, address, cookies)));
    });
    world.far.echo(3000, "Set-Cookie: a=1; HttpOnly\r\nset-cookie: b=2\r\n");
    let proxy = world.proxy(Profile::Dev).await;
    let ask = |place: &str, path: &str| format!("GET ws://{place}{path} HTTP/1.1\r\nHost: {place}\r\n{GO}{PAGE}Cookie: planted=1\r\n\r\n");
    let got = Client::new(&proxy).await.ask(&ask("lo--localhost.invalid:3000", "/live?x")).await;
    assert_eq!((got.status(), got.all("set-cookie").len()), (101, 0), "the engine would keep it for the wrong name");
    assert_eq!(world.far.last().all("cookie"), ["session=1; name=\u{c3}\u{a9}"], "and what came in under this name is not the page's");
    let page = Some("http://localhost:3000".to_owned());
    assert_eq!(*asked.lock().unwrap(), [(page.clone(), "http://localhost:3000/live?x".into(), vec![])]);
    assert_eq!(*jar.lock().unwrap(), [(page, "http://localhost:3000/live?x".into(), vec!["a=1; HttpOnly".into(), "b=2".into()])]);
    for path in ["/none", "/bad"] {
        assert_eq!(Client::new(&proxy).await.ask(&ask("lo--v6.invalid:3000", path)).await.status(), 101);
        assert!(world.far.last().get("cookie").is_none());
    }
    // Any other name has its own cookies, and nobody is asked.
    let n = asked.lock().unwrap().len();
    let got = Client::new(&proxy).await.ask(&ask("shop.localhost:3000", "/live")).await;
    assert_eq!((got.all("set-cookie").len(), world.far.last().all("cookie")), (2, vec!["planted=1"]));
    assert_eq!((asked.lock().unwrap().len(), jar.lock().unwrap().len()), (n, 3));
    // A page that may not ask does not get as far as the cookies.
    let strange = ask("lo--localhost.invalid:3000", "/live").replace(PAGE, "Origin: https://evil.example\r\n");
    assert_eq!(Client::new(&proxy).await.ask(&strange).await.status(), 403);
    assert_eq!(asked.lock().unwrap().len(), n);
}

#[tokio::test]
async fn a_server_that_does_not_want_a_socket() {
    let world = World::new(&[3000]);
    let proxy = world.proxy(Profile::Dev).await;
    let ask = &ways("lo--localhost.invalid:3000", PAGE)[0].1;
    world.far.app(3000, |_| "HTTP/1.1 401 No\r\nContent-Length: 4\r\n\r\nwhy?".into());
    let mut client = Client::new(&proxy).await;
    let got = client.ask(ask).await;
    assert_eq!((got.status(), got.text().as_str(), got.get("upgrade")), (401, "why?", None));
    // Turned into something else than was asked for, or without being asked.
    world.far.app(3000, |_| "HTTP/1.1 101 Go\r\nUpgrade: h2c\r\nConnection: Upgrade\r\n\r\n".into());
    assert_eq!(client.ask(ask).await.status(), 502);
    world.far.app(3000, |_| "HTTP/1.1 101 Go\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n".into());
    assert_eq!(client.ask(&format!("GET http://localhost:3000/ HTTP/1.1\r\nHost: x\r\n{LABEL}\r\n")).await.status(), 502);
}

/// What a worker gets when the server answers like this.
async fn worker(dest: &str, answer: String) -> (Message, Message) {
    let world = World::new(&[3000]);
    world.far.app(3000, move |_| answer.clone());
    let proxy = world.proxy(Profile::Dev).await;
    let lines = "Accept-Encoding: gzip, br\r\nIf-None-Match: \"x\"\r\nIf-Modified-Since: x\r\nRange: bytes=0-1\r\nIf-Range: x\r\n";
    let mut client = Client::new(&proxy).await;
    let got = client.ask(&format!("GET http://localhost:3000/w.js HTTP/1.1\r\nHost: x\r\n{LABEL}Sec-Fetch-Dest: {dest}\r\n{lines}\r\n")).await;
    (got, world.far.last())
}

fn script(more: &str, body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\n{more}Content-Length: {}\r\n\r\n{body}", body.len())
}

#[tokio::test]
async fn workers_get_the_script_first() {
    for dest in ["worker", "sharedworker", "serviceworker"] {
        let (got, saw) = worker(dest, script("", "let a = 1;\nlet b;")).await;
        let text = got.text();
        assert!(text.ends_with("})();let a = 1;\nlet b;") && text.contains("WebSocket") && text.lines().count() == 2, "{text}");
        assert_eq!(got.get("content-length"), Some(text.len().to_string().as_str()));
        assert_eq!((got.all("content-length").len(), got.get("vary")), (1, Some("Sec-Fetch-Dest")));
        assert_eq!(saw.all("accept-encoding"), ["identity"], "there is no putting something in front of a compressed one");
        for name in ["if-none-match", "if-modified-since", "range", "if-range"] {
            assert!(saw.get(name).is_none(), "{name}");
        }
    }
    let (got, saw) = worker("script", script("Vary: Origin\r\n", "let a = 1;")).await;
    assert_eq!(
        (got.text().as_str(), saw.all("accept-encoding"), got.all("vary")),
        ("let a = 1;", vec!["gzip, br"], vec!["Origin", "Sec-Fetch-Dest"]),
        "everything else stays as it is"
    );
}

#[tokio::test]
async fn workers_of_every_kind_and_size() {
    // Part by part, and without a length.
    let (got, _) = worker("worker", "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nle\r\n4\r\nt a;\r\n0\r\n\r\n".into()).await;
    assert!(got.text().ends_with("})();let a;") && got.get("content-length").is_none());
    let (got, _) = worker("worker", script("", "/* a */ 'use strict'; a = 1")).await;
    assert!(got.text().starts_with("'use strict';") && got.text().ends_with("/* a */ 'use strict'; a = 1"));
    // A module runs its imports first, so the script has to be one, and the first.
    let (got, _) = worker("worker", script("", "import{io}from'/io.js';io()")).await;
    let text = got.text();
    assert!(text.starts_with("import\"data:text/javascript,") && text.ends_with("\";import{io}from'/io.js';io()") && text.matches('"').count() == 2, "{text}");
    let (got, _) = worker("worker", script("Content-Security-Policy: script-src 'self'\r\n", "import '/io.js'")).await;
    assert!(got.text().ends_with("})();import '/io.js'") && !got.text().starts_with("import"));
    let long = format!("/*{}*/ import '/a.js'", "x".repeat(200_000));
    let (got, _) = worker("worker", script("", &long)).await;
    assert!(got.text().ends_with(&long));
    // Nothing to put it in front of.
    let (got, _) = worker("worker", "HTTP/1.1 404 No\r\nContent-Length: 2\r\n\r\nno".into()).await;
    assert_eq!((got.status(), got.text().as_str()), (404, "no"));
    let json = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: 2\r\n\r\n{}";
    let (got, _) = worker("worker", json.into()).await;
    assert_eq!((got.text().as_str(), got.get("vary")), ("{}", None), "a worker can import this as well");
    let (got, _) = worker("worker", script("", "")).await;
    assert_eq!(got.text(), "");
    let (got, _) = worker("worker", script("Content-Encoding: gzip\r\n", "\u{1f}")).await;
    assert_eq!((got.status(), got.text().as_str()), (502, "This page could not open: the server sent this worker compressed, although it was asked not to\n"));
    let (got, _) = worker("worker", script("Content-Encoding: identity\r\n", "let a;")).await;
    assert!(got.text().ends_with("})();let a;"));
}
