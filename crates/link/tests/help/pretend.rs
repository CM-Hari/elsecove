//! Plays ssh's side of the control socket, so that a test decides exactly what arrives and when.
use super::{Temporary, soon};
use link::mux::{Limits, Mux};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
};

pub const OPEN: u8 = 90;
pub const CONFIRM: u8 = 91;
pub const OPEN_FAIL: u8 = 92;
pub const ADJUST: u8 = 93;
pub const DATA: u8 = 94;
pub const MORE: u8 = 95;
pub const EOF: u8 = 96;
pub const CLOSE: u8 = 97;
pub const REQUEST: u8 = 98;
pub const REQ_OK: u8 = 99;
pub const REQ_FAIL: u8 = 100;

pub const HELLO: [u8; 12] = [0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0, 4];
pub const AGREED: [u8; 12] = [0, 0, 0, 8, 0x80, 0, 0, 0x0f, 0, 0, 0, 0];

pub fn number(n: u32) -> Vec<u8> {
    n.to_be_bytes().to_vec()
}

pub fn text(s: impl AsRef<[u8]>) -> Vec<u8> {
    [&number(s.as_ref().len() as u32), s.as_ref()].concat()
}

/// A packet as it travels, with its length in front.
pub fn packet(kind: u8, parts: &[Vec<u8>]) -> Vec<u8> {
    let body = parts.concat();
    [number(body.len() as u32 + 2), vec![0, kind], body].concat()
}

#[derive(Debug)]
pub struct Packet {
    pub kind: u8,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn number(&self, at: usize) -> u32 {
        u32::from_be_bytes(self.body[at..at + 4].try_into().unwrap())
    }

    pub fn has(&self, words: &str) -> bool {
        self.body.windows(words.len()).any(|w| w == words.as_bytes())
    }

    /// For an open: the number that our side gave the channel.
    pub fn id(&self) -> Vec<u8> {
        assert_eq!(self.kind, OPEN);
        number(self.number(4 + self.number(0) as usize))
    }
}

pub struct Server(pub UnixStream);

impl Server {
    pub async fn next(&mut self) -> Packet {
        let n = soon(self.0.read_u32()).await.expect("the socket closed");
        let mut all = vec![0; n as usize];
        soon(self.0.read_exact(&mut all)).await.unwrap();
        Packet { kind: all[1], body: all[2..].to_vec() }
    }

    /// The next packet, which has to be of this kind.
    pub async fn expect(&mut self, kind: u8) -> Packet {
        let p = self.next().await;
        assert_eq!(p.kind, kind, "{p:?}");
        p
    }

    /// Nothing may arrive for a moment.
    pub async fn quiet(&mut self) {
        let more = tokio::time::timeout(Duration::from_millis(150), self.0.read_u8()).await;
        assert!(more.is_err(), "something arrived: {more:?}");
    }

    pub async fn raw(&mut self, bytes: &[u8]) {
        soon(self.0.write_all(bytes)).await.unwrap();
    }

    pub async fn send(&mut self, kind: u8, parts: &[Vec<u8>]) {
        self.raw(&packet(kind, parts)).await;
    }

    /// Agrees to the next channel. The server's own number for it is 7.
    pub async fn confirm(&mut self, credit: u32, piece: u32) -> Vec<u8> {
        let id = self.expect(OPEN).await.id();
        self.send(CONFIRM, &[id.clone(), number(7), number(credit), number(piece)]).await;
        id
    }
}

/// Connects without a greeting from the server's side.
pub async fn silent(limits: Limits) -> (tokio::task::JoinHandle<Result<Mux, base::machine::Fault>>, Server) {
    let dir = Temporary::new();
    let path = dir.path().join("c");
    let listener = UnixListener::bind(&path).unwrap();
    let mux = tokio::spawn(async move { Mux::connect_with(&path, limits).await });
    let mut server = Server(soon(listener.accept()).await.unwrap().0);
    let mut asked = [0; 24];
    soon(server.0.read_exact(&mut asked)).await.unwrap();
    assert_eq!(asked, *b"\0\0\0\x08\0\0\0\x01\0\0\0\x04\0\0\0\x08\x10\0\0\x0f\0\0\0\0");
    (mux, server)
}

pub async fn connected(limits: Limits) -> (Mux, Server) {
    let (mux, mut server) = silent(limits).await;
    server.raw(&HELLO).await;
    server.raw(&AGREED).await;
    (soon(mux).await.unwrap().unwrap(), server)
}
