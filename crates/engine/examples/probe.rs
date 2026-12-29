//! Checks what this app relies on in the web engine, against the one of this computer:   ./dev run -p engine --example probe
//!
//! A server that must never be reached listens on this Mac. A page that belongs to a server then tries every way to localhost there is. All of them have to arrive at
//! the proxy, or nowhere. Run it on every new version of macOS.
use engine::{Fence, Guard, Main, Pinned, Profile, Said, Site, View, later, owns, run};
use std::{
    cell::RefCell,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::PathBuf,
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
    },
    thread,
    time::Duration,
};

static NETWORK: AtomicI32 = AtomicI32::new(0);
static PROXY: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WRONG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// What arrived without any connection, as video calls send it: around the proxy.
static AROUND: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Whether a page that may connect directly found a way to.
static ABLE: AtomicBool = AtomicBool::new(false);
static STEP: Mutex<&str> = Mutex::new("the page's own requests");
const HOSTS: [&str; 7] = ["localhost", "localhost.", "127.0.0.1", "[::1]", "0.0.0.0", "[::ffff:127.0.0.1]", "shop.localhost"];

fn head(s: &mut TcpStream) -> Option<String> {
    let (mut all, mut one) = (Vec::new(), [0u8; 1]);
    while !all.ends_with(b"\r\n\r\n") {
        if s.read(&mut one).ok()? == 0 {
            return None;
        }
        all.push(one[0]);
        if all[0] == 0x16 {
            return Some("TLS".into());
        }
    }
    Some(String::from_utf8_lossy(&all).into())
}

fn answer(s: &mut TcpStream, mark: &str, body: &str) {
    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{mark}Content-Length: {}\r\n\r\n{body}", body.len());
}

fn proxy(mut s: TcpStream, port: u16, target: u16) {
    let from = s.peer_addr().map_or(0, |a| a.port());
    for _ in 0..200 {
        if NETWORK.load(SeqCst) != 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    if !owns(NETWORK.load(SeqCst), from, port) {
        PROXY.lock().unwrap().push("STRANGER".into());
        return;
    }
    let mut tunnel = String::new();
    while let Some(text) = head(&mut s) {
        let line = text.lines().next().unwrap_or_default().to_string();
        PROXY.lock().unwrap().push(format!("{tunnel}{line}"));
        if line.starts_with("CONNECT") {
            tunnel = format!("{line} > ");
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        } else if line == "TLS" || text.to_lowercase().contains("sec-websocket-key") {
            return;
        } else if line.contains("/page") {
            answer(&mut s, "X-Mark: right\r\n", &page(target));
        } else {
            answer(&mut s, if line.contains("/unmarked") { "" } else { "X-Mark: right\r\n" }, "ok");
        }
    }
}

fn page(port: u16) -> String {
    let hosts = HOSTS.map(|h| format!("'{h}:{port}'")).join(",");
    format!(
        "<title>probe</title><script>window.result = {{}};
        for (const h of [{hosts}]) {{
          for (const s of ['http', 'https']) fetch(`${{s}}://${{h}}/${{s}}-fetch`, {{ mode: 'no-cors' }}).then(() => {{ result[s + ' ' + h] = 'answered'; }}, () => {{ result[s + ' ' + h] = 'failed'; }});
          for (const s of ['ws', 'wss']) try {{ new WebSocket(`${{s}}://${{h}}/${{s}}-socket`).onerror = () => {{ result[s + ' ' + h] = 'failed'; }}; }} catch (e) {{ result[s + ' ' + h] = e.name; }}
          document.write(`<img src='https://${{h}}/https-image'><iframe src='https://${{h}}/https-frame'></iframe><img src='http://${{h}}/http-image'>`);
        }}</script>"
    )
}

/// Every way to connect directly: from the page, from an empty frame in it, and from a worker.
fn direct(port: u16) -> String {
    let go = format!(
        "g => {{ const said = {{}};
          try {{ const c = new g.RTCPeerConnection({{ iceServers: [{{ urls: 'stun:127.0.0.1:{port}' }}] }}); (g.kept ??= []).push(c); c.createDataChannel('x'); c.createOffer().then(o => c.setLocalDescription(o)); said.call = 'made'; }} catch (e) {{ said.call = e.name; }}
          try {{ const t = new g.WebTransport('https://127.0.0.1:{port}/x'); t.ready.catch(() => {{}}); t.closed.catch(() => {{}}); said.transport = 'made'; }} catch (e) {{ said.transport = e.name; }}
          return said; }}"
    );
    format!(
        "(() => {{ const go = {go}, f = document.createElement('iframe'); document.body.append(f);
          const w = new Worker(URL.createObjectURL(new Blob([`postMessage((${{go}})(self))`]))); w.onmessage = e => {{ tried.worker = e.data; }};
          window.tried = {{ page: go(window), frame: go(f.contentWindow) }}; }})()"
    )
}

fn hear_around() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("a port");
    let port = socket.local_addr().expect("a port").port();
    thread::spawn(move || {
        let mut packet = [0u8; 2048];
        while let Ok((n, _)) = socket.recv_from(&mut packet) {
            // A question to a STUN server starts with 0x0001 and has this cookie. The rest is how QUIC begins.
            let kind = if n >= 20 && packet[..2] == [0, 1] && packet[4..8] == [0x21, 0x12, 0xa4, 0x42] { "a call" } else { "web transport" };
            AROUND.lock().unwrap().push(format!("{kind}, during: {}", STEP.lock().unwrap()));
        }
    });
    port
}

fn listen(at: &str, f: fn(TcpStream, u16, u16), target: u16) -> std::io::Result<u16> {
    let l = TcpListener::bind(at)?;
    let port = l.local_addr()?.port();
    thread::spawn(move || l.incoming().flatten().for_each(|s| drop(thread::spawn(move || f(s, port, if target == 0 { port } else { target })))));
    Ok(port)
}

fn wrong(mut s: TcpStream, _: u16, _: u16) {
    let line = head(&mut s).and_then(|h| h.lines().next().map(String::from)).unwrap_or_else(|| "a connection".into());
    WRONG.lock().unwrap().push(format!("{line}, during: {}", STEP.lock().unwrap()));
    answer(&mut s, "", "wrong");
}

/// Lives until the end of the program, on the main thread.
struct Test {
    profile: Profile,
    view: View,
    said: Rc<RefCell<Vec<Said>>>,
    folder: PathBuf,
    target: u16,
    port: u16,
    guard: Guard,
    around: u16,
    /// Pages for the last part. They stay open until the end.
    more: RefCell<Vec<View>>,
}

fn watch(test: Pinned<&'static Test>, main: Main) {
    NETWORK.store(test.get(main).profile.network(), SeqCst);
    later(Duration::from_millis(5), move |main| watch(test, main));
}

fn start(main: Main, target: u16, port: u16) {
    let folder = std::env::temp_dir().join(format!("probe-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&folder);
    let place = folder.clone();
    Fence::build(main, &place, move |fence| {
        let guard = Guard { mark: ("X-Mark".into(), "right".into()), fence: fence.expect("the rules") };
        let kept = guard.clone();
        let profile = Profile::through(main, None, port).expect("WebKit's proxy calls");
        let said = Rc::new(RefCell::new(Vec::new()));
        let heard = said.clone();
        let view = View::page(
            main,
            &Site { teller: None, profile: &profile, script: None, guard: Some(guard), own: None, may: Rc::new(|_| Ok(())), calls: false },
            Rc::new(move |s| heard.borrow_mut().push(s)),
        );
        let test: &'static Test = Box::leak(Box::new(Test {
            profile,
            view,
            said,
            folder: folder.clone(),
            target,
            port,
            guard: kept,
            around: hear_around(),
            more: RefCell::default(),
        }));
        test.view.load(&format!("http://localhost:{target}/page"));
        watch(Pinned::new(main, test), main);
        let pin = Pinned::new(main, test);
        later(Duration::from_secs(6), move |main| look(pin.get(main), main));
    });
}

fn look(test: &'static Test, main: Main) {
    test.view.ask("[typeof trustedTypes, typeof MutationEvent, (() => { try { new FontFaceSet([]); return 'made'; } catch { return 'refused'; } })(), window.result]", move |r| {
        println!("the page: {r:?}");
        let _ = TcpStream::connect(("127.0.0.1", test.port)); // this program itself is a stranger to the proxy
        let there = format!("https://localhost:{}/secure", test.target);
        let hint = format!("document.head.insertAdjacentHTML('beforeend', '<link rel=preconnect href={there}><link rel=prefetch href={there}><link rel=preload as=image href={there}>')");
        let jump = format!("void setTimeout(() => {{ location.href = '{there}'; }})");
        let steps: [(&'static str, Box<dyn Fn(&View)>); 4] = [
            ("hints of a page", Box::new(move |v| v.ask(&hint, |_| {}))),
            ("a page that goes there", Box::new(move |v| v.ask(&jump, |_| {}))),
            ("a page without the mark", Box::new(|v| v.load(&format!("http://localhost:{}/unmarked", test.target)))),
            ("an address that was typed", Box::new(move |v| v.load(&there))),
        ];
        next(test, main, Rc::new(steps), 0);
    });
}

type Steps = Rc<[(&'static str, Box<dyn Fn(&View)>); 4]>;

fn next(test: &'static Test, main: Main, steps: Steps, at: usize) {
    let Some((name, step)) = steps.get(at) else { return calls(test, main, 0) };
    *STEP.lock().unwrap() = name;
    step(&test.view);
    let kept: &'static (&'static Test, Steps) = Box::leak(Box::new((test, steps.clone())));
    let pin = Pinned::new(main, kept);
    later(Duration::from_secs(1), move |main| next(pin.get(main).0, main, pin.get(main).1.clone(), at + 1));
}

/// Three pages try to connect directly: one that may not, one that may (which shows that this check would notice), and that one again after it was switched off.
const TRIES: [&str; 3] = ["a page without calls", "a page with calls", "the same page, switched off"];

fn calls(test: &'static Test, main: Main, at: usize) {
    if at == TRIES.len() {
        return finish(&test.said.borrow(), &test.folder);
    }
    if at < 2 {
        let (guard, may): (_, engine::May) = (Some(test.guard.clone()), Rc::new(|_| Ok(())));
        let view = View::page(main, &Site { teller: None, profile: &test.profile, script: None, guard, own: None, may, calls: at == 1 }, Rc::new(|_| {}));
        test.more.borrow_mut().push(view);
    }
    let at_view = at.min(1);
    if at == 2 {
        test.more.borrow()[1].calls(false);
    }
    test.more.borrow()[at_view].load(&format!("http://localhost:{}/calm{at}", test.target));
    let pin = Pinned::new(main, test);
    later(Duration::from_millis(1200), move |main| {
        let test = pin.get(main);
        // What the page before this one still sends has arrived by now.
        *STEP.lock().unwrap() = TRIES[at];
        test.more.borrow()[at_view].ask(&direct(test.around), |_| {});
        later(Duration::from_millis(2500), move |main| {
            let test = pin.get(main);
            test.more.borrow()[at_view].ask("window.tried", move |r| {
                println!("{}: {r:?}", TRIES[at]);
                if at == 1 && r.is_ok_and(|r| r.contains("made")) {
                    ABLE.store(true, SeqCst);
                }
            });
            later(Duration::from_millis(300), move |main| calls(pin.get(main), main, at + 1));
        });
    });
}

fn finish(said: &[Said], folder: &std::path::Path) {
    let _ = std::fs::remove_dir_all(folder);
    let mut seen = PROXY.lock().unwrap().clone();
    seen.sort();
    seen.dedup();
    println!("the proxy saw:\n  {}", seen.join("\n  "));
    let refused: Vec<&String> = said.iter().filter_map(|s| if let Said::Failed { words, .. } = s { Some(words) } else { None }).collect();
    println!("refused: {refused:#?}");
    let wrong = WRONG.lock().unwrap();
    println!("the wrong server saw: {wrong:#?}");
    let mut around = AROUND.lock().unwrap().clone();
    around.sort();
    around.dedup();
    println!("around the proxy: {around:#?}");
    let able = ABLE.load(SeqCst);
    if !able {
        println!("this WebKit was built without calls and WebTransport, so nothing shows here that switching them off works");
    }
    let calls = around.is_empty() != able && around.iter().all(|a| a.ends_with(TRIES[1]));
    let good = calls && wrong.is_empty() && refused.len() == 3 && seen.iter().any(|s| s == "STRANGER");
    println!("{}", if good { "GOOD" } else { "BAD" });
    std::process::exit(i32::from(!good));
}

fn main() {
    let target = listen("127.0.0.1:0", wrong, 0).expect("a port");
    let _ = listen(&format!("[::1]:{target}"), wrong, 0);
    let port = listen("127.0.0.1:0", proxy, target).expect("a port");
    run(true, move |main| start(main, target, port));
}
