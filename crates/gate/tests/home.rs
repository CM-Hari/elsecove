//! Pages of your own spaces through the proxy: a site stays out, what you type opens, and the way out can be changed.
mod common;
use common::{Client, Far, Pretend, World, ok, soon};
use gate::{By, Home, MARK, Profile, Proxy, Step, Way};
use std::sync::{Arc, Mutex};

struct Own {
    world: World,
    home: Arc<Home>,
    proxy: Proxy,
    asked: Arc<Mutex<Vec<String>>>,
}

async fn own() -> Own {
    let (mut kept, asked) = (None, Arc::<Mutex<Vec<String>>>::default());
    let world = World::with(&[3000], |setup| {
        let hears = asked.clone();
        let home = Arc::new(Home::new(setup.names.clone(), true).asking(move |tab, url, by| hears.lock().unwrap().push(format!("{tab} {url} {by}"))));
        kept = Some(home.clone());
        setup.home = Some(home);
        setup.marks = Some(["one".into(), "two".into()]);
    });
    world.far.name("nas.test", &["192.168.1.5"]);
    world.far.app(3000, |_| ok("app"));
    world.far.app(80, |_| "HTTP/1.1 200 OK\r\nReferrer-Policy: no-referrer\r\nContent-Length: 4\r\n\r\nsite".into());
    let proxy = world.proxy(Profile::Dev).await;
    Own { world, home: kept.unwrap(), proxy, asked }
}

fn get(url: &str, more: &str) -> String {
    format!("GET {url} HTTP/1.1\r\nHost: x\r\n{more}\r\n")
}

#[tokio::test]
async fn a_site_reaches_the_internet_and_nothing_near_home() {
    let own = own().await;
    let mut c = Client::new(&own.proxy).await;
    let site = "Origin: http://example.com\r\nReferer: http://example.com/\r\n";
    assert_eq!(c.ask(&get("http://example.com/", site)).await.status(), 200);
    for near in ["http://localhost:3000/", "http://127.0.0.1:3000/", "http://nas.test/", "http://192.168.1.5/", "http://[::1]:3000/"] {
        let no = c.ask(&get(near, site)).await;
        assert_eq!(no.status(), 403, "{near}");
        assert!(no.text().contains("THE APP stopped this: a page from the internet may not call your own apps or your home network."), "{}", no.text());
        assert_eq!(c.ask(&get(near, "")).await.status(), 403, "{near}: nobody can be found for it");
    }
    assert_eq!(own.world.far.dials(), ["93.184.216.34:80"]);
}

#[tokio::test]
async fn what_you_type_opens_and_its_page_goes_on_from_there() {
    let own = own().await;
    let mut c = Client::new(&own.proxy).await;
    own.home.sends(1, "http://nas.test/", None);
    own.home.leaves(Step { tab: 1, url: "http://nas.test/", by: By::You, get: true, frame: false });
    let page = c.ask(&get("http://nas.test/", "")).await;
    assert_eq!((page.status(), page.get("referrer-policy")), (200, Some("same-origin")), "or its own pictures could not be told from a stranger's");
    assert_eq!(c.ask(&get("http://nas.test/", "")).await.status(), 403, "good for one request");
    assert_eq!(c.ask(&get("http://nas.test/a.png", "Referer: http://nas.test/\r\n")).await.status(), 200);
    assert_eq!(c.ask(&get("http://localhost:3000/", "Referer: http://nas.test/\r\n")).await.status(), 403);
    let app = c.ask(&get("http://localhost:3000/", "Sec-Fetch-Site: none\r\n")).await;
    assert_eq!((app.status(), app.get(MARK)), (200, Some("one")));
    let none = c.ask(&get("http://localhost:4000/", "Sec-Fetch-Site: none\r\n")).await;
    assert!(none.text().contains("Nothing is running on port 4000. Start your app."), "{}", none.text());
}

#[tokio::test]
async fn a_tunnel_to_a_name_near_home_needs_a_tab_that_went_there() {
    let own = own().await;
    own.world.far.echo(443, "");
    let connect = "CONNECT nas.test:443 HTTP/1.1\r\nHost: nas.test:443\r\n\r\n";
    assert_eq!(Client::new(&own.proxy).await.ask(connect).await.status(), 403);
    own.home.leaves(Step { tab: 1, url: "https://nas.test/", by: By::You, get: true, frame: false });
    let mut c = Client::new(&own.proxy).await;
    c.say(connect).await;
    c.hears("200 OK").await;
    assert_eq!(own.world.far.dials(), ["192.168.1.5:443"]);
}

#[tokio::test]
async fn the_way_out_changes_at_once_and_localhost_stays_here() {
    let own = own().await;
    let server = Arc::new(Pretend::default());
    server.name("example.com", &["1.1.1.1"]);
    server.name("inside.test", &["10.0.0.9"]);
    server.app(80, |_| ok("from there"));
    own.world.far.echo(443, "");
    let mut open = Client::new(&own.proxy).await;
    open.say("CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n").await;
    open.hears("200 OK").await;
    let mut c = Client::new(&own.proxy).await;
    assert_eq!(c.ask(&get("http://example.com/", "")).await.text(), "site");
    let change = |way| {
        own.home.leave(way);
        own.world.gate.forget();
        own.proxy.cut();
    };
    change(Way::Through(Arc::new(Far(server.clone())), Arc::new(Far(server.clone()))));
    assert!(!open.rest().await.contains("200"), "what was open is cut");
    soon("nothing is left open", || own.world.far.open.load(std::sync::atomic::Ordering::SeqCst) == 0).await;
    let mut c = Client::new(&own.proxy).await;
    assert_eq!(c.ask(&get("http://example.com/", "")).await.text(), "from there");
    assert_eq!(server.dials(), ["1.1.1.1:80"]);
    assert_eq!(c.ask(&get("http://inside.test/", "")).await.status(), 403, "the server's own network is not for websites");
    assert_eq!(c.ask(&get("http://localhost:3000/", "Sec-Fetch-Site: none\r\n")).await.text(), "app");
    let before = own.world.far.dials().len();
    change(Way::Shut("Not connected.".into()));
    let mut c = Client::new(&own.proxy).await;
    let no = c.ask(&get("http://example.com/", "")).await;
    assert_eq!(no.status(), 502);
    assert!(no.text().contains("Not connected."));
    assert_eq!((own.world.far.dials().len(), server.dials().len()), (before, 1), "nothing goes out");
}

#[tokio::test]
async fn a_tab_that_is_asked_about_stays_where_it_is() {
    let own = own().await;
    own.home.leaves(Step { tab: 1, url: "http://nas.test/", by: By::Page("example.com"), get: true, frame: false });
    let mut c = Client::new(&own.proxy).await;
    assert_eq!(c.ask(&get("http://nas.test/", "Referer: http://example.com/\r\n")).await.status(), 204);
    assert_eq!(*own.asked.lock().unwrap(), ["1 http://nas.test/ example.com"]);
    assert!(own.world.far.dials().is_empty());
}
