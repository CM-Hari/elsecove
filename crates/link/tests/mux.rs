//! The control socket against a pretend ssh that splits, cuts, delays and lies.
// Windows logs in by itself, without a control socket.
#![cfg(unix)]
mod help;
use base::machine::{Fault, Kind};
use help::{pretend::*, soon};
use link::mux::{Limits, Mux};
use std::{sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MB: u32 = 1 << 20;

/// The fault that a read or a write failed with.
fn fault(e: std::io::Error) -> Fault {
    e.get_ref().and_then(|e| e.downcast_ref::<Fault>()).cloned().unwrap_or_else(|| Fault::new(Kind::Other, e.to_string()))
}

async fn opened(credit: u32, piece: u32) -> (Arc<Mux>, Server, link::channel::Channel, Vec<u8>) {
    let (mux, mut server) = connected(Limits::default()).await;
    let (channel, id) = tokio::join!(mux.open("localhost", 3000), server.confirm(credit, piece));
    (Arc::new(mux), server, channel.unwrap(), id)
}

async fn started(command: &'static str) -> (Arc<Mux>, Server, link::mux::Session, Vec<u8>) {
    let (mux, mut server) = connected(Limits::default()).await;
    let answer = async {
        let id = server.confirm(MB, 32768).await;
        let asked = server.expect(REQUEST).await;
        assert_eq!(asked.body, [number(7), text("exec"), vec![1], text(command)].concat());
        server.send(REQ_OK, std::slice::from_ref(&id)).await;
        id
    };
    let (session, id) = tokio::join!(mux.exec(command), answer);
    (Arc::new(mux), server, session.unwrap(), id)
}

#[tokio::test]
async fn a_greeting_in_single_bytes_is_understood() {
    let (mux, mut server) = silent(Limits::default()).await;
    for b in [HELLO, AGREED].concat() {
        server.raw(&[b]).await;
        tokio::task::yield_now().await;
    }
    assert!(!soon(mux).await.unwrap().unwrap().closed());
}

#[tokio::test]
async fn a_greeting_that_says_no_is_an_error() {
    let (mux, mut server) = silent(Limits::default()).await;
    server.raw(&[0, 0, 0, 8, 0x80, 0, 0, 2, 0, 0, 0, 0]).await;
    assert_eq!(soon(mux).await.unwrap().err(), Some(Fault::new(Kind::Broken, "unexpected control-socket reply 0x80000002")));
    for bytes in [&b""[..], b"\0\0\0\x02\0\0", b"\xff\0\0\0"] {
        let (mux, mut server) = silent(Limits::default()).await;
        server.raw(bytes).await;
        drop(server);
        assert_eq!(soon(mux).await.unwrap().err().map(|f| f.kind), Some(Kind::Down));
    }
}

#[tokio::test]
async fn an_open_asks_for_the_right_thing() {
    let (mux, mut server) = connected(Limits::default()).await;
    let (_, p) = tokio::join!(tokio::time::timeout(Duration::from_millis(50), mux.open("::1", 65535)), server.expect(OPEN));
    assert_eq!(p.body, [text("direct-tcpip"), number(0), number(2 * MB), number(32768), text("::1"), number(65535), text("127.0.0.1"), number(0)].concat());
}

#[tokio::test]
async fn packets_split_anywhere_and_many_at_once_arrive_whole() {
    let (_mux, mut server, mut channel, id) = opened(MB, 32768).await;
    let words: Vec<String> = (0..300).map(|i| format!("piece {i};")).collect();
    let all: Vec<u8> = words.iter().flat_map(|w| packet(DATA, &[id.clone(), text(w)])).collect();
    let feed = async {
        server.raw(&all[..2000]).await;
        for b in &all[2000..2400] {
            server.raw(&[*b]).await;
        }
        for part in all[2400..].chunks(777) {
            server.raw(part).await;
            tokio::task::yield_now().await;
        }
        server.send(EOF, std::slice::from_ref(&id)).await;
    };
    let mut got = String::new();
    let (n, ()) = tokio::join!(soon(channel.read_to_string(&mut got)), feed);
    n.unwrap();
    assert_eq!(got, words.concat());
}

#[tokio::test]
async fn the_largest_packet_fits_and_a_larger_one_ends_the_link() {
    let (mux, mut server, mut channel, id) = opened(MB, 32768).await;
    let most = vec![9; (1 << 20) - 10];
    let mut got = vec![0; most.len()];
    let whole = packet(DATA, &[id, text(&most)]);
    let (read, ()) = tokio::join!(soon(channel.read_exact(&mut got)), server.raw(&whole));
    read.unwrap();
    assert!(got == most && !mux.closed());
    server.raw(&number(MB + 1)).await;
    soon(mux.gone()).await;
}

#[tokio::test]
async fn a_malformed_packet_ends_the_link_and_everything_on_it() {
    let id = number(0);
    let bad = [
        ("cut short", [number(4), vec![0, CONFIRM, 0, 0]].concat()),
        ("empty", number(0)),
        ("gigabytes long", number(0xffff_fff0)),
        ("data longer than its packet", packet(DATA, &[id.clone(), number(5000), b"hi".to_vec()])),
        ("data shorter than its packet", packet(DATA, &[id.clone(), number(1), b"hi".to_vec()])),
        ("errors with a wrong length", packet(MORE, &[id.clone(), number(1), number(u32::MAX), b"hi".to_vec()])),
        ("room without a number", packet(ADJUST, &[id.clone(), vec![1]])),
        ("a request that is cut", packet(REQUEST, &[id.clone(), text("exit-status")])),
        ("a result that is cut", packet(REQUEST, &[id, text("exit-status"), vec![0, 0, 0]])),
    ];
    for (what, bytes) in bad {
        let (mux, mut server, mut channel, _) = opened(MB, 32768).await;
        let waiting = tokio::spawn({
            let mux = mux.clone();
            async move { mux.open("localhost", 1).await.err() }
        });
        server.expect(OPEN).await;
        server.raw(&bytes).await;
        soon(mux.gone()).await;
        let lost = Fault::new(Kind::Down, "SSH connection lost");
        assert_eq!(soon(waiting).await.unwrap().as_ref(), Some(&lost), "{what}");
        assert_eq!(fault(soon(channel.read_u8()).await.unwrap_err()), lost, "{what}");
        assert_eq!(fault(soon(channel.write_all(b"x")).await.unwrap_err()), lost, "{what}");
        assert_eq!(mux.open("localhost", 1).await.err(), Some(lost), "{what}");
        assert!(mux.closed() && mux.count() == 0, "{what}");
    }
}

#[tokio::test]
async fn unknown_channels_and_messages_are_ignored() {
    let (mux, mut server, mut channel, id) = opened(MB, 32768).await;
    server.send(DATA, &[number(99), text("not yours")]).await;
    server.send(CLOSE, &[number(99)]).await;
    server.send(OPEN, &[text("x11"), number(0), number(1), number(1)]).await;
    server.send(80, &[]).await;
    server.send(101, &[vec![1, 2, 3]]).await;
    server.send(CONFIRM, &[id.clone(), number(1234), number(0), number(0)]).await; // a second answer changes nothing
    server.send(DATA, &[id, text("ok")]).await;
    let mut got = [0; 2];
    soon(channel.read_exact(&mut got)).await.unwrap();
    channel.write_all(b"x").await.unwrap();
    assert_eq!(server.expect(DATA).await.number(0), 7);
    assert!(&got == b"ok" && !mux.closed());
}

#[tokio::test]
async fn refused_channels_say_why() {
    let (mux, mut server) = connected(Limits::default()).await;
    for (reason, words, told) in [(2, "Connection refused", "Connection refused"), (1, "", "open failed")] {
        let answer = async {
            let id = server.expect(OPEN).await.id();
            server.send(OPEN_FAIL, &[id, number(reason), text(words), text("")]).await;
        };
        let (r, ()) = tokio::join!(mux.open("localhost", 9), answer);
        assert_eq!(r.err(), Some(Fault::new(Kind::Open(reason), told)));
    }
    let (r, _) = tokio::join!(mux.open("localhost", 9), server.confirm(MB, 0)); // it would never take any data
    assert_eq!(r.err(), Some(Fault::new(Kind::Broken, "the server would not take any data")));
    server.expect(CLOSE).await;
    let refuse = async {
        let id = server.confirm(MB, 32768).await;
        assert!(server.expect(REQUEST).await.has("subsystem"));
        server.send(REQ_FAIL, std::slice::from_ref(&id)).await;
        server.expect(CLOSE).await;
        server.send(CLOSE, &[id]).await;
    };
    let (r, ()) = tokio::join!(mux.subsystem("sftp"), refuse);
    assert_eq!(r.err(), Some(Fault::new(Kind::Refused, "the server refused its sftp service")));
    help::until("no channel is left", || mux.count() == 0).await;
}

#[tokio::test]
async fn an_answer_that_comes_too_late_closes_the_channel() {
    let (mux, mut server) = connected(Limits { wait: Duration::from_millis(100), ..Limits::default() }).await;
    let (r, p) = tokio::join!(mux.open("db", 5432), server.expect(OPEN));
    assert_eq!(r.err(), Some(Fault::new(Kind::Timeout, "no answer from db:5432")));
    server.quiet().await;
    server.send(CONFIRM, &[p.id(), number(7), number(MB), number(32768)]).await;
    server.send(DATA, &[p.id(), text("hello?")]).await;
    assert_eq!(server.expect(CLOSE).await.number(0), 7);
    server.send(CLOSE, &[p.id()]).await;
    help::until("the channel is forgotten", || mux.count() == 0).await;

    let (r, p) = tokio::join!(mux.exec("sleep 9"), async {
        let id = server.confirm(MB, 32768).await;
        server.expect(REQUEST).await;
        id
    });
    assert_eq!(r.err(), Some(Fault::new(Kind::Timeout, "no answer from the command")));
    assert!(server.expect(REQUEST).await.has("TERM")); // it may have started
    server.expect(CLOSE).await;
    server.send(REQ_OK, std::slice::from_ref(&p)).await;
    server.send(CLOSE, &[p]).await;
    help::until("the command is forgotten", || mux.count() == 0).await;
}

#[tokio::test]
async fn a_server_that_sends_more_than_it_may_is_cut_off() {
    let (mux, mut server, mut channel, id) = opened(MB, 32768).await;
    let piece = packet(DATA, &[id, text(vec![0; 32000])]);
    for _ in 0..400 {
        server.raw(&piece).await; // nobody reads it
    }
    server.expect(CLOSE).await;
    let e = fault(soon(channel.read_u8()).await.unwrap_err());
    assert_eq!(e, Fault::new(Kind::Broken, "the server sent more than it was allowed to"));
    assert!(!mux.closed()); // the others go on
}

#[tokio::test]
async fn only_reading_gives_the_server_more_room() {
    let (_mux, mut server, mut session, id) = started("make").await;
    let piece = packet(DATA, &[id.clone(), text(vec![1; 32768])]);
    for _ in 0..48 {
        server.raw(&piece).await; // 1.5 of the 2 MB
    }
    server.quiet().await;
    // What a command prints as errors is taken at once, but gives no room for what nobody has read.
    server.send(MORE, &[id.clone(), number(1), text(vec![2; 32768])]).await;
    server.quiet().await;
    let mut got = vec![0; 32 * 32768];
    soon(session.channel.read_exact(&mut got)).await.unwrap();
    let room = server.expect(ADJUST).await;
    assert!(room.number(0) == 7 && (1 << 20..=33 * 32768).contains(&room.number(4)), "{}", room.number(4));
    assert_eq!(session.channel.errors().len(), 32768);
}

#[tokio::test]
async fn a_channel_nobody_reads_does_not_hold_up_the_others() {
    let (mux, mut server, mut slow, first) = opened(MB, 32768).await;
    let (other, second) = tokio::join!(mux.open("localhost", 3001), server.confirm(MB, 32768));
    let mut other = other.unwrap();
    for _ in 0..64 {
        server.send(DATA, &[first.clone(), text(vec![1; 32768])]).await; // all the room it has
    }
    let mut got = [0; 5];
    for _ in 0..50 {
        server.send(DATA, &[second.clone(), text("quick")]).await;
        soon(other.read_exact(&mut got)).await.unwrap();
    }
    let mut late = vec![0; 2 << 20];
    soon(slow.read_exact(&mut late)).await.unwrap();
    assert!(late.iter().all(|b| *b == 1));
}

#[tokio::test]
async fn writing_keeps_to_the_room_the_server_gives() {
    let (_mux, mut server, mut channel, id) = opened(100, 30).await;
    let writer = tokio::spawn(async move {
        channel.write_all(&[5; 170]).await.unwrap();
        channel.shutdown().await.unwrap();
        channel
    });
    for n in [30, 30, 30, 10] {
        assert_eq!(server.expect(DATA).await.number(4), n);
    }
    server.quiet().await;
    server.send(ADJUST, &[id.clone(), number(50)]).await;
    server.send(ADJUST, &[id, number(1000)]).await;
    let mut rest = 0;
    let end = loop {
        let p = server.next().await;
        if p.kind != DATA {
            break p;
        }
        rest += p.number(4);
    };
    assert!(rest == 70 && end.kind == EOF);
    let e = soon(writer).await.unwrap().write_all(b"x").await.unwrap_err();
    assert_eq!(e.to_string(), "channel closed");
}

#[tokio::test]
async fn a_socket_that_is_behind_makes_the_writers_wait() {
    let (mux, mut server, mut one, _) = opened(u32::MAX, 32768).await;
    let (two, _) = tokio::join!(mux.open("localhost", 3001), server.confirm(u32::MAX, 32768));
    let mut two = two.unwrap();
    // The pretend ssh reads nothing now.
    let block = vec![0; 32768];
    let fill = async |c: &mut link::channel::Channel| {
        let mut n = 0usize;
        while let Ok(r) = tokio::time::timeout(Duration::from_millis(200), c.write(&block)).await {
            n += r.unwrap();
        }
        n
    };
    let (a, b) = tokio::join!(fill(&mut one), fill(&mut two));
    assert!(a + b < 1 << 20, "{a} + {b} bytes were taken");
    let more = tokio::spawn(async move { tokio::join!(one.write_all(&[1]), two.write_all(&[2])) });
    let mut left = (a + b + 2) as u64;
    while left > 0 {
        left -= u64::from(server.expect(DATA).await.number(4));
    }
    let (x, y) = soon(more).await.unwrap();
    x.and(y).unwrap();
}

#[tokio::test]
async fn what_arrived_before_the_end_can_still_be_read() {
    let (mux, mut server, mut channel, id) = opened(MB, 32768).await;
    server.send(DATA, &[id.clone(), text("last words")]).await;
    server.send(EOF, std::slice::from_ref(&id)).await;
    server.send(CLOSE, &[id]).await;
    server.expect(CLOSE).await;
    assert_eq!(channel.write_all(b"x").await.unwrap_err().to_string(), "channel closed");
    let mut got = String::new();
    soon(channel.read_to_string(&mut got)).await.unwrap();
    assert!(got == "last words" && mux.count() == 0 && !mux.closed());
}

#[tokio::test]
async fn a_connection_the_other_side_ended_is_closed_even_if_nobody_reads() {
    let (_mux, mut server, mut channel, id) = opened(MB, 32768).await;
    server.send(EOF, &[id]).await;
    server.expect(CLOSE).await;
    assert_eq!(channel.write_all(b"GET /").await.unwrap_err().to_string(), "channel closed");
}

#[tokio::test]
async fn a_write_that_waits_fails_when_the_server_closes() {
    let (_mux, mut server, mut channel, id) = opened(0, 32768).await;
    let writer = tokio::spawn(async move { channel.write_all(b"x").await.unwrap_err().to_string() });
    server.quiet().await;
    server.send(CLOSE, &[id]).await;
    assert_eq!(soon(writer).await.unwrap(), "closed by server");
}

#[tokio::test]
async fn commands_give_their_output_errors_and_result() {
    let (_mux, mut server, mut session, id) = started("make test").await;
    server.send(DATA, &[id.clone(), text("out")]).await;
    server.send(MORE, &[id.clone(), number(1), text("err")]).await;
    server.send(REQUEST, &[id.clone(), text("exit-status"), vec![0], number(3)]).await;
    server.send(EOF, std::slice::from_ref(&id)).await;
    server.send(CLOSE, &[id]).await;
    let mut out = String::new();
    soon(session.channel.read_to_string(&mut out)).await.unwrap();
    assert_eq!((out.as_str(), session.channel.errors().as_slice(), soon(session.ended).await), ("out", &b"err"[..], Some(3)));
}

#[tokio::test]
async fn a_command_without_a_result_ends_without_one() {
    let (_mux, mut server, session, id) = started("killed").await;
    server.send(REQUEST, &[id.clone(), text("exit-signal"), vec![0], text("KILL"), vec![0], text(""), text("")]).await;
    server.send(CLOSE, &[id]).await;
    assert_eq!(soon(session.ended).await, None);
    let (_mux, mut server, session, id) = started("closes its output and goes on").await;
    server.send(EOF, &[id]).await;
    let start = std::time::Instant::now();
    assert_eq!(soon(session.ended).await, None);
    assert!((2.5..6.0).contains(&start.elapsed().as_secs_f32()));
}

#[tokio::test]
async fn dropping_a_command_stops_it() {
    let (_mux, mut server, session, id) = started("sleep 1000").await;
    drop(session.channel);
    let stop = server.expect(REQUEST).await;
    assert_eq!(stop.body, [number(7), text("signal"), vec![0], text("TERM")].concat());
    server.expect(CLOSE).await;
    server.send(REQUEST, &[id.clone(), text("exit-status"), vec![0], number(143)]).await;
    server.send(CLOSE, &[id]).await;
    assert_eq!(soon(session.ended).await, Some(143));
}

#[tokio::test]
async fn requests_nobody_understands_get_a_no() {
    let (mux, mut server, _channel, id) = opened(MB, 32768).await;
    server.send(REQUEST, &[id.clone(), text("keepalive@openssh.com"), vec![1]]).await;
    assert_eq!(server.expect(REQ_FAIL).await.number(0), 7);
    server.send(REQUEST, &[id.clone(), text("whatever"), vec![0]]).await;
    server.quiet().await;
    // One that keeps asking and never takes an answer is not worth keeping.
    let flood = packet(REQUEST, &[id, text("?"), vec![1]]).repeat(4000);
    while !mux.closed() {
        let _ = tokio::time::timeout(Duration::from_millis(100), server.0.write_all(&flood)).await;
    }
}

#[tokio::test]
async fn closing_the_link_fails_what_is_open() {
    let (mux, server, mut channel, _) = opened(MB, 32768).await;
    let reader = tokio::spawn(async move { fault(channel.read_u8().await.unwrap_err()) });
    tokio::task::yield_now().await;
    drop(mux);
    assert_eq!(soon(reader).await.unwrap(), Fault::new(Kind::Down, "SSH connection lost"));
    let mut server = server;
    let mut rest = Vec::new();
    let _ = soon(server.0.read_to_end(&mut rest)).await; // and the socket is closed
}
