//! Which page may reach what, asked of the gate itself, as the app does.
mod common;
use base::machine::Kind;
use common::{OWN, TYPED, World, dev, headers, ok};
use gate::{Asker, Body, Gate, MARK, PASS, Profile, Reply, Request};
use std::sync::atomic::Ordering;

async fn get(gate: &Gate, asker: &Asker, url: &str, lines: &[(&str, &str)]) -> (u16, String) {
    let reply = gate.carry(asker, Request { headers: headers(lines), ..Request::get(url) }).await;
    (reply.status, text(reply).await)
}

async fn text(reply: Reply) -> String {
    String::from_utf8(reply.body.all(1 << 20).await.unwrap()).unwrap()
}

/// The server's app on 3000, asked by a page with these labels. Gives the status, and whether the app heard of it.
async fn asked(method: &str, lines: &[(&str, &str)], origin: Option<&str>) -> (u16, usize) {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("secret"));
    let asker = Asker { profile: Profile::Dev, origin: origin.map(str::to_owned) };
    let body = if method == "POST" { Body::whole("a=1") } else { Body::empty() };
    let reply = world.gate.carry(&asker, Request { method: method.into(), url: "http://localhost:3000/x".into(), headers: headers(lines), body }).await;
    let status = reply.status;
    let body = text(reply).await;
    assert_eq!(status == 200, body.contains("secret"));
    if status == 403 {
        assert_eq!(world.told(), ["Blocked localhost:3000 a public page tried to call your dev server"]);
        assert!(world.far.dials().is_empty(), "nothing may be dialled for a page that may not ask");
    }
    (status, world.far.seen())
}

const REFUSED: (u16, usize) = (403, 0);
const FINE: (u16, usize) = (200, 1);

fn from<'a>(site: &'a str, mode: &'a str, dest: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![("Sec-Fetch-Site", site), ("Sec-Fetch-Mode", mode), ("Sec-Fetch-Dest", dest)]
}

#[tokio::test]
async fn an_image_of_a_strange_website_is_refused() {
    assert_eq!(asked("GET", &from("cross-site", "no-cors", "image"), None).await, REFUSED);
}

#[tokio::test]
async fn a_script_of_a_strange_website_is_refused() {
    assert_eq!(asked("GET", &from("cross-site", "no-cors", "script"), None).await, REFUSED);
}

#[tokio::test]
async fn a_post_of_a_strange_website_that_needs_no_answer_is_refused() {
    let lines = [&from("cross-site", "no-cors", "empty")[..], &[("Origin", "https://evil.example")]].concat();
    assert_eq!(asked("POST", &lines, None).await, REFUSED);
}

#[tokio::test]
async fn a_frame_in_a_strange_website_is_refused() {
    assert_eq!(asked("GET", &from("cross-site", "navigate", "iframe"), None).await, REFUSED);
}

#[tokio::test]
async fn a_sandboxed_frame_of_a_strange_website_is_refused() {
    let lines = [&from("cross-site", "cors", "empty")[..], &[("Origin", "null")]].concat();
    assert_eq!(asked("GET", &lines, None).await, REFUSED);
    assert_eq!(asked("GET", &lines, Some("null")).await, REFUSED);
}

#[tokio::test]
async fn a_blob_worker_of_a_strange_website_is_refused() {
    let lines = [&from("cross-site", "cors", "empty")[..], &[("Origin", "https://evil.example")]].concat();
    assert_eq!(asked("GET", &lines, None).await, REFUSED);
}

#[tokio::test]
async fn a_form_of_a_strange_website_is_refused_even_when_it_moves_the_tab() {
    let lines = [&from("cross-site", "navigate", "document")[..], &[("Origin", "https://evil.example")]].concat();
    assert_eq!(asked("POST", &lines, None).await, REFUSED);
}

#[tokio::test]
async fn the_page_itself_is_served() {
    assert_eq!(asked("GET", OWN, None).await, FINE);
    assert_eq!(asked("POST", OWN, Some("http://localhost:3000")).await, FINE);
    assert_eq!(asked("GET", TYPED, None).await, FINE);
}

#[tokio::test]
async fn a_sign_in_page_may_send_the_tab_back() {
    let lines = [&from("cross-site", "navigate", "document")[..], &[("Referer", "https://login.example/")]].concat();
    assert_eq!(asked("GET", &lines, None).await, FINE);
    assert_eq!(asked("GET", &lines, Some("https://login.example")).await, FINE);
}

#[tokio::test]
async fn without_labels_nobody_gets_in() {
    assert_eq!(asked("GET", &[], None).await, REFUSED);
    assert_eq!(asked("GET", &[], Some("http://localhost:3000")).await, REFUSED, "the app's word is a second check, and does not stand in for the first");
}

#[tokio::test]
async fn when_the_app_and_the_labels_disagree_it_is_refused() {
    let own = |origin| [OWN, &[("Origin", origin)]].concat();
    assert_eq!(asked("GET", OWN, Some("https://evil.example")).await, REFUSED);
    assert_eq!(asked("GET", &own("http://localhost:3000"), Some("https://evil.example")).await, REFUSED);
    assert_eq!(asked("GET", &own("http://localhost:3000"), Some("http://localhost:4000")).await, REFUSED);
    assert_eq!(asked("GET", &own("http://localhost:3000"), Some("not an address")).await, REFUSED);
    assert_eq!(asked("GET", &own("http://localhost:3000"), Some("http://localhost:3000")).await, FINE);
    assert_eq!(asked("GET", TYPED, Some("https://evil.example")).await, REFUSED, "no page can ask as if a person had typed it");
}

#[tokio::test]
async fn what_the_web_profile_cannot_reach() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("secret"));
    world.far.app(80, |_| ok("public"));
    let web = Asker::new(Profile::Web);
    for (name, found) in [("home.example", "127.0.0.1"), ("lan.example", "192.168.1.1"), ("cloud.example", "169.254.169.254"), ("self.example", "198.41.0.4")] {
        world.far.name(name, &["93.184.216.34", found]);
    }
    for host in [
        "localhost:3000",
        "127.0.0.1:3000",
        "[::1]:3000",
        "app.localhost:3000",
        "2130706433:3000",
        "0x7f.1:3000",
        "0177.0.0.1:3000",
        "[::ffff:127.0.0.1]:3000",
        "10.0.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "[fd00:ec2::254]",
        "[fe80::1]",
        "0.0.0.0:3000",
    ]
    .iter()
    .chain(&[
        "home.example:3000",
        "lan.example",
        "cloud.example",
        "self.example:3000",
        "198.41.0.4:3000",
        "[::ffff:198.41.0.4]:3000",
        "[2620:0:0::53]:3000",
    ]) {
        assert_eq!(get(&world.gate, &web, &format!("http://{host}/"), TYPED).await.0, 403, "{host}");
    }
    assert!(world.far.dials().is_empty());
    assert_eq!(world.told().len(), 21);
    assert_eq!(get(&world.gate, &web, "http://example.com/", TYPED).await, (200, "public".into()));
    assert_eq!(world.far.dials(), ["93.184.216.34:80"], "the checked address is dialled, not the name");
}

#[tokio::test]
async fn a_name_that_changes_its_address_is_refused() {
    let world = World::new(&[80]);
    world.far.app(80, |_| ok("page"));
    for asker in [Asker::new(Profile::Web), dev()] {
        world.far.name("rebind.example", &["93.184.216.34"]);
        assert_eq!(get(&world.gate, &asker, "http://rebind.example/", TYPED).await.0, 200);
        world.far.name("rebind.example", &["127.0.0.1"]);
        assert_eq!(
            get(&world.gate, &asker, "http://rebind.example/", TYPED).await,
            (403, page("Blocked", "rebind.example is a loopback address (127.0.0.1)", false))
        );
    }
}

#[tokio::test]
async fn a_server_that_cannot_say_who_it_is() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    world.far.blind.store(true, Ordering::SeqCst);
    assert_eq!(get(&world.gate, &dev(), "http://localhost:3000/", OWN).await.0, 200);
    let (status, text) = get(&world.gate, &dev(), "http://example.com/", OWN).await;
    assert_eq!((status, text.contains("THE APP could not read the server's own addresses")), (403, true), "{text}");
}

fn page(title: &str, text: &str, waits: bool) -> String {
    let again = if waits { "<meta http-equiv=\"refresh\" content=\"2\">" } else { "" };
    let style = ":root{color-scheme:light dark}body{font:15px/1.55 system-ui,sans-serif;margin:22vh auto 0;max-width:30rem;padding:0 24px;overflow-wrap:anywhere}h1{font-size:20px;line-height:28px;font-weight:500;margin:0 0 8px}p{margin:0;opacity:.75}";
    let head = "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">";
    format!("{head}<title>{title}</title>{again}\n<style>{style}</style>\n<h1>{title}</h1><p>{text}</p>")
}

#[tokio::test]
async fn ports_have_to_be_allowed_and_can_be_at_any_moment() {
    let world = World::new(&[]);
    world.far.app(3000, |_| ok("app"));
    let url = "http://localhost:3000/";
    assert_eq!(get(&world.gate, &dev(), url, TYPED).await, (403, page("Blocked", "port 3000 on the server is not allowed yet", false)));
    assert_eq!(get(&world.gate, &dev(), url, OWN).await, (403, "Blocked: port 3000 on the server is not allowed yet\n".into()));
    assert_eq!(world.events.lock().unwrap()[0].port, Some(3000), "the app can offer to allow it");
    world.grants.allow(3000);
    assert_eq!(get(&world.gate, &dev(), url, TYPED).await, (200, "app".into()));
    world.grants.forbid(3000);
    assert_eq!(get(&world.gate, &dev(), url, TYPED).await.0, 403);
}

#[tokio::test]
async fn pages_that_wait_until_there_is_something() {
    let world = World::new(&[3000]);
    let url = "http://localhost:3000/";
    let nobody = "Nothing is running on port 3000 on the server. Start your app there.";
    assert_eq!(
        get(&world.gate, &dev(), url, TYPED).await,
        (502, page("Nothing is running there yet", &format!("{nobody} This page opens by itself once it does."), true))
    );
    assert_eq!(world.told(), ["Http localhost:3000".to_owned(), format!("Failed localhost:3000 {nobody}")]);
    world.far.lost.store(true, Ordering::SeqCst);
    let lost = page("Reconnecting to the server", "The SSH connection dropped. This page reloads as soon as it is back.", true);
    assert_eq!(get(&world.gate, &dev(), url, TYPED).await, (502, lost));
    world.far.lost.store(false, Ordering::SeqCst);
    world.far.app(3000, |_| ok("app"));
    assert_eq!(get(&world.gate, &dev(), url, TYPED).await, (200, "app".into()));
    // Only on the server itself can a person start something.
    world.far.fault(80, Kind::Open(2), "Connection refused");
    assert_eq!(get(&world.gate, &dev(), "http://example.com/", TYPED).await, (502, page("This page could not open", "Connection refused", false)));
}

#[tokio::test]
async fn a_pass_is_for_one_port_and_one_request() {
    let world = World::new(&[3000]);
    for port in [3000, 4000, 5000] {
        world.far.app(port, |_| ok("app"));
    }
    let strange = from("cross-site", "cors", "empty");
    let pass = world.gate.pass(4000, false).unwrap();
    let with = |id: &str| [&strange[..], &[(PASS, id)]].concat().into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect::<Vec<_>>();
    let ask = async |port: u16, lines: Vec<(String, String)>| {
        let lines: Vec<(&str, &str)> = lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        get(&world.gate, &dev(), &format!("http://localhost:{port}/"), &lines).await.0
    };
    assert_eq!(ask(4000, with(pass.id())).await, 200);
    assert!(world.far.last().get(PASS).is_none(), "the server must not learn it");
    assert_eq!(ask(5000, with(pass.id())).await, 403);
    assert_eq!(ask(3000, with(pass.id())).await, 403);
    assert_eq!(ask(4000, with("guess")).await, 403);
    let (id, web) = (pass.id().to_owned(), Asker::new(Profile::Web));
    assert_eq!(get(&world.gate, &web, "http://localhost:4000/", &[(PASS, &id)]).await.0, 403, "it does not open localhost to the web profile");
    drop(pass);
    assert_eq!(ask(4000, with(&id)).await, 403);
    // An encrypted connection cannot carry it, so there the next one counts.
    let pass = world.gate.pass(4000, true).unwrap();
    assert!(world.gate.tunnel(&dev(), "localhost", 4000).await.is_ok());
    assert!(world.gate.tunnel(&dev(), "localhost", 4000).await.is_err());
    drop(pass);
    let pass = world.gate.pass(4000, true).unwrap();
    drop(pass);
    assert!(world.gate.tunnel(&dev(), "localhost", 4000).await.is_err());
}

#[tokio::test]
async fn every_answer_has_the_mark_and_only_ours() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| "HTTP/1.1 200 OK\r\nX-Own-Mark: mine\r\nx-own-mark: theirs\r\nContent-Length: 0\r\n\r\n".into());
    let (one, two) = (world.gate.mark(Profile::Dev), world.gate.mark(Profile::Web));
    assert!(one.len() == 32 && two.len() == 32 && one != two && one != World::new(&[]).gate.mark(Profile::Dev));
    for (url, status) in [("http://localhost:3000/", 200), ("http://localhost:4000/", 403), ("http://localhost:3001/", 403), ("nonsense", 400)] {
        let reply = world.gate.carry(&dev(), Request { headers: headers(TYPED), ..Request::get(url) }).await;
        assert_eq!((reply.status, reply.headers.all(MARK).collect::<Vec<_>>()), (status, vec![one.as_bytes()]), "{url}");
    }
    let reply = world.gate.carry(&Asker::new(Profile::Web), Request::get("http://localhost:3000/")).await;
    assert_eq!(reply.headers.one(MARK), Some(two.as_bytes()));
    // A page must not be able to hand the server what it knows about it.
    get(&world.gate, &dev(), "http://localhost:3000/", &[OWN, &[(MARK, one)]].concat()).await;
    assert!(world.far.last().get(MARK).is_none());
}

#[tokio::test]
async fn odd_requests_from_the_app_are_turned_away() {
    let world = World::new(&[3000]);
    world.far.app(3000, |_| ok("app"));
    let ask = async |method: &str, url: &str, lines: &[(&str, &str)]| {
        world.gate.carry(&dev(), Request { method: method.into(), headers: headers(lines), ..Request::get(url) }).await.status
    };
    let url = "http://localhost:3000/";
    for bad in ["", "GET /x HTTP/1.1\r\nA:", "CONNECT", "G T"] {
        assert_eq!(ask(bad, url, OWN).await, 400, "{bad:?}");
    }
    assert_eq!(ask("GET", url, &[("A", "b\r\nC: d")]).await, 400);
    assert_eq!(ask("GET", url, &[("A\r\nB", "c")]).await, 400);
    assert_eq!(ask("GET", url, &[("Host", "localhost:3000"), ("host", "evil.example")]).await, 400);
    for bad in ["https://localhost:3000/", "ws://localhost:3000/", "file:///etc/passwd", "", "http://"] {
        assert_eq!(ask("GET", bad, OWN).await, 400, "{bad:?}");
    }
    assert!(world.far.dials().is_empty());
}
