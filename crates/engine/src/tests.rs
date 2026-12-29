//! The same for every system.
use crate::{decode, owns, unpack};
use std::net::{TcpListener, TcpStream};

#[test]
fn unpacks_what_servers_pack() {
    // printf 'hello hello hello' | gzip -n
    let packed = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0, 0x80, 0x88, 0xf9, 0xe5, 17, 0, 0, 0];
    assert_eq!(unpack(&packed, "gzip", 100).as_deref(), Some(&b"hello hello hello"[..]));
    assert_eq!(unpack(&packed[10..], "deflate", 100).as_deref(), Some(&b"hello hello hello"[..]));
    assert_eq!(unpack(&packed, "gzip", 16), None, "no more than was asked for");
    for bad in [&packed[..0], &packed[..3], &packed[..9], b"not packed at all, just text"] {
        assert_eq!(unpack(bad, "gzip", 100), None);
    }
    assert_eq!(unpack(&packed, "br", 100), None);
}

#[test]
fn reads_other_ways_of_writing() {
    assert_eq!(decode(b"caf\xe9 \x80", "ISO-8859-1").as_deref(), Some("café €"));
    assert_eq!(decode(b"\x93\xfa\x96\x7b", "shift_jis").as_deref(), Some("日本"));
    assert_eq!(decode(b"x", "no-such-thing"), None);
}

#[test]
fn knows_its_own_connections_only() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = server.local_addr().unwrap().port();
    let client = TcpStream::connect(("127.0.0.1", to)).unwrap();
    let (me, from) = (std::process::id() as i32, client.local_addr().unwrap().port());
    assert!(owns(me, from, to));
    assert!(!owns(me, from, to ^ 1), "another target");
    assert!(!owns(me, from ^ 1, to), "another source");
    assert!(!owns(1, from, to) && !owns(0, from, to) && !owns(-1, from, to), "another process");
    drop(client);
    assert!(!owns(me, from, to), "closed");
}
