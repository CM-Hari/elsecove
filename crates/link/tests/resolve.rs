//! Looking names up on a server that answers only when it is told to.
mod help;
use base::machine::{Fault, Kind, Later, Machine, Output, Running, Wire};
use help::{soon, until};
use link::resolve::{Resolver, Times};
#[cfg(unix)]
use link::{ThisComputer, resolve::own_addresses};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream},
    sync::mpsc,
};

struct Slow(mpsc::UnboundedSender<DuplexStream>);

impl Machine for Slow {
    fn up(&self) -> bool {
        true
    }

    fn open<'a>(&'a self, _: &'a str, _: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async { Err(Fault::new(Kind::Other, "")) })
    }

    fn run<'a>(&'a self, _: &'a str, _: Option<&'a [u8]>, _: usize) -> Later<'a, Result<Output, Fault>> {
        Box::pin(async { Err(Fault::new(Kind::Down, "SSH connection lost")) })
    }

    fn start<'a>(&'a self, _: &'a str) -> Later<'a, Result<Running, Fault>> {
        Box::pin(async {
            let (ours, far) = tokio::io::duplex(1 << 20);
            self.0.send(far).map_err(|_| Fault::new(Kind::Down, "SSH connection lost"))?;
            Ok(Running { wire: Box::new(ours), ended: Box::pin(std::future::pending()) })
        })
    }
}

fn resolver(keep: u64, wait: u64) -> (Arc<Resolver>, mpsc::UnboundedReceiver<DuplexStream>) {
    let (tell, commands) = mpsc::unbounded_channel();
    let times = Times { keep: Duration::from_millis(keep), wait: Duration::from_millis(wait) };
    (Arc::new(Resolver::with(Arc::new(Slow(tell)), times)), commands)
}

fn ask(r: &Arc<Resolver>, name: String) -> tokio::task::JoinHandle<Result<Vec<String>, Fault>> {
    let r = r.clone();
    tokio::spawn(async move { r.lookup(&name).await })
}

async fn next(far: &mut BufReader<DuplexStream>) -> (String, String) {
    let mut line = String::new();
    soon(far.read_line(&mut line)).await.unwrap();
    let (id, name) = line.trim().split_once(' ').unwrap();
    (id.into(), name.into())
}

#[tokio::test]
async fn a_page_that_asks_for_thousands_of_names_cannot_flood_the_server() {
    let (r, mut commands) = resolver(30_000, 8_000);
    let all: Vec<_> = (0..3000).map(|i| ask(&r, format!("n{i}.example"))).collect();
    until("the rest is turned away", || all.iter().filter(|one| one.is_finished()).count() == 3000 - 624).await;
    let mut far = BufReader::new(soon(commands.recv()).await.unwrap());
    let mut done = 0;
    while done < 624 {
        // Never more than 24 at once: the next ones come only when these are answered.
        let asked = [next(&mut far).await, next(&mut far).await].map(|(id, _)| format!("{id} 93.184.216.34\n"));
        assert!(far.buffer().split(|b| *b == b'\n').filter(|l| !l.is_empty()).count() <= 24);
        soon(far.write_all(asked.concat().as_bytes())).await.unwrap();
        done += asked.len();
    }
    let mut turned_away = 0;
    for one in all {
        match soon(one).await.unwrap() {
            Ok(ips) => assert_eq!(ips, ["93.184.216.34"]),
            Err(e) => {
                assert!(e.words.starts_with("too many names at once, so n") && e.words.ends_with(".example was not looked up"));
                turned_away += 1;
            }
        }
    }
    assert_eq!(turned_away, 3000 - 624);
    let late = ask(&r, "late.example".into());
    let (id, name) = next(&mut far).await;
    assert_eq!(name, "late.example");
    far.write_all(format!("{id} ::1 1.1.1.1\n").as_bytes()).await.unwrap();
    assert_eq!(soon(late).await.unwrap().unwrap(), ["::1", "1.1.1.1"]);
}

#[tokio::test]
async fn an_answer_is_shared_and_kept_for_a_while() {
    let (r, mut commands) = resolver(300, 8_000);
    let both = [ask(&r, "a".into()), ask(&r, "a".into())];
    let mut far = BufReader::new(soon(commands.recv()).await.unwrap());
    let (id, _) = next(&mut far).await;
    far.write_all(format!("ready\n{id} 1.1.1.1").as_bytes()).await.unwrap(); // a line in two parts
    tokio::time::sleep(Duration::from_millis(30)).await;
    far.write_all(b"1\n").await.unwrap();
    for one in both {
        assert_eq!(soon(one).await.unwrap().unwrap(), ["1.1.1.11"]);
    }
    assert_eq!(soon(r.lookup("a")).await.unwrap(), ["1.1.1.11"]); // nobody is asked
    tokio::time::sleep(Duration::from_millis(350)).await;
    let again = ask(&r, "a".into());
    let (id, name) = next(&mut far).await;
    assert_eq!((id.as_str(), name.as_str()), ("2", "a"));
    far.write_all(b"2\n").await.unwrap();
    assert!(soon(again).await.unwrap().unwrap().is_empty());
}

#[tokio::test]
async fn a_name_without_an_answer_is_given_up_and_can_be_asked_again() {
    let (r, mut commands) = resolver(30_000, 100);
    let one = ask(&r, "a".into());
    let mut far = BufReader::new(soon(commands.recv()).await.unwrap());
    assert_eq!(soon(one).await.unwrap().unwrap_err().words, "lookup of a timed out");
    far.write_all(b"1 9.9.9.9\n").await.unwrap(); // too late
    let two = ask(&r, "a".into());
    assert_eq!(next(&mut far).await.0, "1");
    assert_eq!(next(&mut far).await.0, "2");
    far.write_all(b"2 1.1.1.1\n").await.unwrap();
    assert_eq!(soon(two).await.unwrap().unwrap(), ["1.1.1.1"]);
}

#[tokio::test]
async fn when_the_command_ends_it_is_started_again() {
    let (r, mut commands) = resolver(30_000, 8_000);
    for end in ["", "a line without an end"] {
        let one = ask(&r, "a".into());
        let mut far = BufReader::new(soon(commands.recv()).await.unwrap());
        next(&mut far).await;
        if !end.is_empty() {
            let _ = far.write_all(end.repeat(10_000).as_bytes()).await; // longer than any answer
        }
        drop(far);
        assert_eq!(soon(one).await.unwrap().unwrap_err().words, "lookup of a failed");
    }
    drop(commands); // from here on the server cannot be reached
    assert_eq!(soon(r.lookup("a")).await.unwrap_err().words, "lookup of a failed");
}

#[tokio::test]
async fn dropping_the_resolver_ends_the_command() {
    let (r, mut commands) = resolver(30_000, 8_000);
    let one = ask(&r, "a".into());
    let mut far = BufReader::new(soon(commands.recv()).await.unwrap());
    next(&mut far).await;
    one.abort();
    let _ = one.await;
    drop(r);
    assert_eq!(soon(far.read_line(&mut String::new())).await.unwrap(), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn it_works_with_the_shell_and_the_names_of_this_computer() {
    let here = Arc::new(ThisComputer::default());
    let r = Resolver::new(here.clone());
    let ips = soon(r.lookup("localhost")).await.unwrap();
    assert!(ips.iter().any(|a| a == "127.0.0.1" || a == "::1"), "{ips:?}");
    assert!(own_addresses(&*here).await.unwrap().contains(&"127.0.0.1".parse().unwrap()));
    let (tell, _) = mpsc::unbounded_channel();
    assert_eq!(own_addresses(&Slow(tell)).await, None); // not known is not the same as none
}
