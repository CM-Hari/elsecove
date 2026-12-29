//! For the tests: the saved answers of the original, and a machine that only pretends.
#![allow(dead_code)] // each test uses some of it
use base::machine::{Fault, Kind, Later, Machine, Output, Running, Wire};
use serde_json::Value;
use std::sync::Mutex;
use tokio::io::AsyncWriteExt;

/// Reads the answers of the original, which `make.mjs` writes down.
pub fn saved(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// Spells every number the same way. JavaScript has one kind of number, serde_json has three.
fn even(value: Value) -> Value {
    match value {
        Value::Number(n) => Value::from(n.as_f64().unwrap()),
        Value::Array(list) => list.into_iter().map(even).collect(),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, even(v))).collect()),
        other => other,
    }
}

/// Compares them as text, so that the order of the keys counts too. Lists what differs, because one difference seldom comes alone.
pub fn compare(name: &str, rows: impl IntoIterator<Item = (String, Value, Value)>) {
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (what, got, want) in rows {
        n += 1;
        let (got, want) = (even(got).to_string(), even(want).to_string());
        if got != want {
            wrong.push(format!("{what:?}\n    here:     {got}\n    original: {want}"));
        }
    }
    println!("{name}: {n} compared");
    assert!(n > 0, "nothing was compared");
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
}

/// All cores of this computer. A container may use fewer, and only that is what Rust would tell.
pub fn cores() -> usize {
    let all = std::fs::read_to_string("/proc/cpuinfo").map_or(0, |t| t.lines().filter(|l| l.starts_with("processor")).count());
    if all > 0 { all } else { std::thread::available_parallelism().unwrap().get() }
}

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// A machine that gives the same answer to everything, and remembers what it was asked.
#[derive(Default)]
pub struct Pretend {
    pub answer: Vec<u8>,
    pub code: Option<u32>,
    pub down: bool,
    /// For a command that goes on: how many bytes it says at once. Nothing means all of them.
    pub bit: usize,
    pub asked: Mutex<Vec<String>>,
}

impl Pretend {
    pub fn says(answer: impl Into<Vec<u8>>) -> Self {
        Self { answer: answer.into(), code: Some(0), ..Self::default() }
    }

    pub fn asked(&self) -> String {
        self.asked.lock().unwrap().last().cloned().unwrap()
    }
}

impl Machine for Pretend {
    fn up(&self) -> bool {
        !self.down
    }

    fn open<'a>(&'a self, _: &'a str, _: u16) -> Later<'a, Result<Box<dyn Wire>, Fault>> {
        Box::pin(async { Err(Fault::new(Kind::Refused, "there are no ports here")) })
    }

    fn run<'a>(&'a self, command: &'a str, _: Option<&'a [u8]>, most: usize) -> Later<'a, Result<Output, Fault>> {
        self.asked.lock().unwrap().push(command.into());
        let out = self.answer[..self.answer.len().min(most)].to_vec();
        Box::pin(async move { if self.down { Err(Fault::new(Kind::Down, "gone")) } else { Ok(Output { code: self.code, out, errors: Vec::new() }) } })
    }

    fn start<'a>(&'a self, command: &'a str) -> Later<'a, Result<Running, Fault>> {
        self.asked.lock().unwrap().push(command.into());
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let (answer, bit, code) = (self.answer.clone(), if self.bit == 0 { usize::MAX } else { self.bit }, self.code);
        let work = tokio::spawn(async move {
            for part in answer.chunks(bit.min(1 << 16)) {
                if far.write_all(part).await.is_err() {
                    return None;
                }
            }
            code
        });
        let down = self.down;
        Box::pin(async move {
            if down {
                Err(Fault::new(Kind::Down, "gone"))
            } else {
                Ok(Running { wire: Box::new(near), ended: Box::pin(async move { work.await.ok().flatten() }) })
            }
        })
    }
}
