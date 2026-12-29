//! Compares with what the original answers. tests/golden/make.mjs writes those answers down.
use crate::{
    Options,
    hosts::{Config, destination},
    login::{master_args, shell_args},
    resolve::{Resolver, own_addresses},
    shared::{plain, quote},
};
use base::machine::{Fault, Kind, Later, Machine, Output, Running, Wire};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    net::IpAddr,
    sync::{Arc, Mutex},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

fn golden(part: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("../tests/golden/golden.json")).unwrap();
    let list = all[part].as_array().unwrap().clone();
    assert!(!list.is_empty());
    list
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| text(x).into()).collect()
}

#[test]
fn ssh_configs() {
    let home = crate::folder::Folder::new().unwrap();
    let ssh = home.path().join(".ssh");
    for case in golden("hosts") {
        let _ = fs::remove_dir_all(&ssh);
        fs::create_dir(&ssh).unwrap();
        for (name, words) in case["files"].as_object().unwrap() {
            let file = ssh.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text(words)).unwrap();
        }
        let config = Config::of(home.path());
        assert_eq!(config.names(), texts(&case["names"]), "{case}");
        assert_eq!(serde_json::to_value(config.addresses()).unwrap(), case["addresses"], "{case}");
    }
}

#[test]
fn what_a_person_types() {
    for case in golden("destination") {
        assert_eq!(destination(text(&case[0])).as_deref(), case[1].as_str(), "{case}");
    }
}

#[test]
fn quotes_and_addresses() {
    for case in golden("quote") {
        assert_eq!(quote(text(&case[0])), text(&case[1]));
    }
    for case in golden("plain") {
        assert_eq!(plain(text(&case[0])), text(&case[1]));
    }
}

#[test]
fn what_ssh_is_told() {
    for case in golden("logins") {
        let options = Options { args: texts(&case["args"]), alive_interval: case["interval"].as_u64().unwrap() as u32, ..Options::default() };
        assert_eq!(master_args("ana@shop", &options, "CTL", case["batch"].as_bool().unwrap()), texts(&case["login"]));
        assert_eq!(shell_args("ana@shop", &options, "CTL"), texts(&case["shell"]));
    }
}

/// A machine that writes down what it is asked and says what the test wants.
#[derive(Default)]
struct Pretend {
    asked: Mutex<Vec<String>>,
    says: Vec<u8>,
    wire: Mutex<Option<DuplexStream>>,
}

impl Machine for Pretend {
    fn up(&self) -> bool {
        true
    }

    fn open<'a>(&'a self, _: &'a str, _: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async { Err(Fault::new(Kind::Other, "")) })
    }

    fn run<'a>(&'a self, command: &'a str, _: Option<&'a [u8]>, _: usize) -> Later<'a, Result<Output, Fault>> {
        self.asked.lock().unwrap().push(command.into());
        Box::pin(async { Ok(Output { code: Some(0), out: self.says.clone(), errors: Vec::new() }) })
    }

    fn start<'a>(&'a self, command: &'a str) -> Later<'a, Result<Running, Fault>> {
        self.asked.lock().unwrap().push(command.into());
        let wire = self.wire.lock().unwrap().take().unwrap();
        Box::pin(async { Ok(Running { wire: Box::new(wire), ended: Box::pin(std::future::pending()) }) })
    }
}

#[tokio::test]
async fn names_and_the_answers_to_them() {
    let commands = &golden("commands")[0];
    for case in golden("answers") {
        let (ours, mut far) = tokio::io::duplex(65536);
        let machine = Arc::new(Pretend { wire: Mutex::new(Some(ours)), ..Pretend::default() });
        let resolver = Resolver::new(machine.clone());
        let answer = async {
            let mut ask = [0; 12];
            far.read_exact(&mut ask).await.unwrap();
            assert_eq!(&ask, b"1 a.example\n");
            far.write_all(format!("ready\n\n0 9.9.9.9\n2 9.9.9.9\n{}\n", text(&case[0])).as_bytes()).await.unwrap();
        };
        let (got, ()) = tokio::join!(resolver.lookup("a.example"), answer);
        assert_eq!(got.unwrap(), texts(&case[1]), "{case}");
        assert_eq!(machine.asked.lock().unwrap().as_slice(), [text(&commands["lookup"])]);
    }
    for case in golden("names") {
        let (ours, mut far) = tokio::io::duplex(65536);
        let resolver = Resolver::new(Arc::new(Pretend { wire: Mutex::new(Some(ours)), ..Pretend::default() }));
        let asked = tokio::select! { r = resolver.lookup(text(&case[0])) => { assert_eq!(r, Ok(vec![])); false }, n = far.read_u8() => n.is_ok() };
        assert_eq!(asked, case[1].as_bool().unwrap(), "{case}");
    }
}

#[tokio::test]
async fn a_servers_own_addresses() {
    let commands = &golden("commands")[0];
    for case in golden("own") {
        let machine = Pretend { says: text(&case[0]).into(), ..Pretend::default() };
        let got = own_addresses(&machine).await;
        let expected = case[1].as_array().map(|all| all.iter().map(|a| text(a).parse().unwrap()).collect::<HashSet<IpAddr>>());
        assert_eq!(got, expected, "{case}");
        assert_eq!(machine.asked.lock().unwrap().as_slice(), [text(&commands["own"])]);
    }
}
