//! A proxy on 127.0.0.1 for the pages of one profile. The port says which profile is asking, and the app says whether a connection is its own.
//! It is a thin layer: what may pass is decided in `gate.rs`.
use crate::gate::{Asker, Gate};
use crate::head::{Ask, Framing};
use crate::policy::Profile;
use crate::talk::{begins, next_ask, one, refuse};
use crate::web::Address;
use crate::wires::{Line, join};
use base::machine::{Fault, Kind};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::task::{JoinHandle, JoinSet, spawn_blocking};

/// Says whether the program at the other end is this app's own engine.
type Ours = Arc<dyn Fn(SocketAddr) -> bool + Send + Sync>;

/// Runs until it is dropped. Then every connection through it ends too.
pub struct Proxy {
    port: u16,
    task: JoinHandle<()>,
    cut: Arc<Notify>,
}

impl Proxy {
    /// `ours` is asked about each new connection before a byte of it is read, and gets the address at its other end. It may take its time: nobody else waits for it.
    pub async fn start(gate: Gate, profile: Profile, ours: impl Fn(SocketAddr) -> bool + Send + Sync + 'static) -> Result<Proxy, Fault> {
        let fault = |e: std::io::Error| Fault::new(Kind::Other, e.to_string());
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(fault)?;
        let port = listener.local_addr().map_err(fault)?.port();
        let cut = Arc::new(Notify::new());
        let task = tokio::spawn(listen(listener, gate, profile, Arc::new(ours), cut.clone()));
        Ok(Proxy { port, task, cut })
    }
    /// The port on 127.0.0.1, for http and for https alike.
    pub fn port(&self) -> u16 {
        self.port
    }
    /// Ends every connection there is now. New ones are welcome.
    pub fn cut(&self) {
        self.cut.notify_one();
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn listen(listener: TcpListener, gate: Gate, profile: Profile, ours: Ours, cut: Arc<Notify>) {
    let mut open = JoinSet::new(); // ends with this task, and every connection with it
    loop {
        tokio::select! {
            Some(_) = open.join_next(), if !open.is_empty() => {}
            () = cut.notified() => open.abort_all(),
            next = listener.accept() => match next {
                Ok((wire, from)) => _ = open.spawn(admit(wire, from, gate.clone(), profile, ours.clone())),
                // Too many open files, for example. Asking again at once would only keep the processor busy.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }
}

async fn admit(wire: TcpStream, from: SocketAddr, gate: Gate, profile: Profile, ours: Ours) {
    // An answer that never comes, because the question crashed, is a no.
    if spawn_blocking(move || ours(from)).await.unwrap_or(false) {
        let _ = wire.set_nodelay(true);
        front(gate, Asker::new(profile), Line::new(Box::new(wire))).await;
    }
}

/// One connection from the browser. It may ask for a different host each time.
async fn front(gate: Gate, asker: Asker, mut line: Line) {
    while let Some(ask) = next_ask(&mut line, gate.mark(asker.profile)).await {
        if ask.method == "CONNECT" {
            return connect(gate, asker, line, ask).await;
        }
        let url = ask.target.clone();
        match one(&gate, &asker, line, ask, url).await {
            Some(again) => line = again,
            None => return,
        }
    }
}

/// `host:port`, with nothing in it that a web address would read differently.
fn read_place(target: &str) -> Option<(&str, u16)> {
    let (host, port) = target.rsplit_once(':')?;
    let fine = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b)) && port.bytes().all(|b| b.is_ascii_digit());
    port.parse().ok().filter(|_| fine).map(|port| (host, port))
}

async fn connect(gate: Gate, asker: Asker, mut line: Line, ask: Ask) {
    let place = read_place(&ask.target).filter(|_| ask.framing == Framing::Length(0));
    let Some((host, port)) = place else { return refuse(&mut line, 400, gate.mark(asker.profile)).await };
    let yes = b"HTTP/1.1 200 OK\r\n\r\n";
    // In a tunnel to the server's localhost, or to port 80, there may be an ordinary request, and that gets the same checks as any other.
    if port == 80 || gate.is_local(host) {
        if line.writer.write_all(yes).await.is_ok() {
            inside(gate, asker, host, port, line).await;
        }
        return;
    }
    match gate.tunnel(&asker, host, port).await {
        Ok(server) => {
            if line.writer.write_all(yes).await.is_ok() {
                join(line.whole(None), server).await;
            }
        }
        Err(why) => refuse(&mut line, if matches!(why.kind, Kind::Blocked(_)) { 403 } else { 502 }, gate.mark(asker.profile)).await,
    }
}

async fn inside(gate: Gate, asker: Asker, host: &str, port: u16, mut line: Line) {
    if !begins(&mut line).await {
        return;
    }
    if line.reader.held().first() == Some(&0x16) {
        // TLS: the contents are not visible here
        if let Ok(server) = gate.tunnel(&asker, host, port).await {
            join(line.whole(None), server).await;
        }
        return;
    }
    let mark = gate.mark(asker.profile);
    let Some(Address { host, .. }) = Address::parse(&format!("http://{host}:{port}/")) else { return refuse(&mut line, 400, mark).await };
    while let Some(ask) = next_ask(&mut line, mark).await {
        if !ask.target.starts_with('/') || ask.method == "CONNECT" {
            return refuse(&mut line, 400, mark).await;
        }
        let url = format!("http://{host}:{port}{}", ask.target);
        match one(&gate, &asker, line, ask, url).await {
            Some(again) => line = again,
            None => return,
        }
    }
}
