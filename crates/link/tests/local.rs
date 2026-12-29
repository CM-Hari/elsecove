//! This computer as a machine.
// Windows has no `sh`.
#![cfg(unix)]
mod help;
use base::machine::{Kind, MOST, Machine, Output, Running};
use help::{Temporary, soon, sshd::alive, until};
use link::ThisComputer;
use std::{fs, net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

#[tokio::test]
async fn commands_run_in_the_shell() {
    let here = ThisComputer::default();
    let done = soon(here.run("cat; echo oh >&2; exit 3", Some(b"in"), MOST)).await.unwrap();
    assert_eq!(done, Output { code: Some(3), out: b"in".into(), errors: b"oh\n".into() });
    assert_eq!(soon(here.run("cat", None, MOST)).await.unwrap().code, Some(0));
    let big = vec![b'x'; 1 << 20];
    assert_eq!(soon(here.run("cat", Some(&big), MOST)).await.unwrap().out.len(), big.len());
    let exact = soon(here.run("printf 12345", None, 5)).await.unwrap();
    assert_eq!((exact.code, exact.out.as_slice()), (Some(0), &b"12345"[..]));
    let wild = soon(here.run("yes", None, 1000)).await.unwrap();
    assert!(wild.code.is_none() && wild.out.len() == 1000);
}

#[tokio::test]
async fn a_command_that_takes_too_long_ends_with_all_it_started() {
    let dir = Temporary::new();
    let file = dir.path().join("pid");
    let here = ThisComputer { patience: Duration::from_millis(500) };
    let command = format!("echo so far; sleep 1000 & echo $! > '{}'; wait", file.display());
    let done = soon(here.run(&command, None, MOST)).await.unwrap();
    assert_eq!((done.code, done.out.as_slice()), (None, &b"so far\n"[..]));
    let pid: u32 = fs::read_to_string(&file).unwrap().trim().parse().unwrap();
    until("what it started is gone too", || !alive(pid)).await;
}

#[tokio::test]
async fn a_command_that_goes_on_can_be_fed_and_ends_when_it_is_dropped() {
    let here = ThisComputer::default();
    let mut echo = here.start("while read -r l; do echo \"<$l>\"; done; exit 4").await.unwrap();
    echo.wire.write_all(b"one\n").await.unwrap();
    let mut got = [0; 6];
    soon(echo.wire.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"<one>\n");
    echo.wire.shutdown().await.unwrap();
    assert_eq!(soon(echo.ended).await, Some(4));

    let (quiet, pid) = stubborn(&here).await;
    drop(quiet.wire);
    assert_eq!(soon(quiet.ended).await, None);
    until("it is stopped, though it does not listen", || !alive(pid)).await;
}

/// A command whose child does not end when it is asked to. Its number is the child's.
async fn stubborn(here: &ThisComputer) -> (Running, u32) {
    let mut quiet = here.start("(trap '' TERM; exec sleep 1000) & sleep 0.2; echo $!; wait").await.unwrap();
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        line.push(soon(quiet.wire.read_u8()).await.unwrap());
    }
    let pid = String::from_utf8(line).unwrap().trim().parse().unwrap();
    assert!(alive(pid));
    (quiet, pid)
}

#[test]
fn nothing_is_left_when_the_app_ends_in_the_middle_of_it() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (quiet, pid) = runtime.block_on(async { stubborn(&ThisComputer::default()).await });
    drop(runtime);
    assert!((0..200).any(|_| !alive(pid) || {
        std::thread::sleep(Duration::from_millis(10));
        false
    }));
    drop(quiet);
}

#[tokio::test]
async fn ports_of_this_computer_can_be_opened() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = server.local_addr().unwrap().port();
    let here = ThisComputer::default();
    assert!(here.up());
    let (wire, far) = tokio::join!(here.open("localhost", port), server.accept());
    far.unwrap().0.write_all(b"hello").await.unwrap();
    let mut got = String::new();
    soon(wire.unwrap().read_to_string(&mut got)).await.unwrap();
    assert_eq!(got, "hello");
    drop(server);
    // A program that another test starts right now holds a copy of the port for a moment.
    let nothing = soon(async {
        loop {
            match here.open("localhost", port).await {
                Err(e) => break e,
                Ok(_) => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
    });
    let nothing = nothing.await;
    assert_eq!((nothing.kind, nothing.words.as_str()), (Kind::Open(2), "Connection refused"));
}
