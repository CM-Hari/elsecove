//! Whole conversations with an AI tool, and the reader of lines.
mod golden;
use base::machine::{Fault, Kind};
use golden::{as_the_original, compare, saved};
use serde_json::{Value, json};
use std::{
    pin::Pin,
    sync::Mutex,
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, ReadBuf};
use tools::mcp::{About, Answer, Lines, Mcp};

/// Gives out its pieces one by one, as a socket would.
struct Pieces(std::vec::IntoIter<Vec<u8>>);

impl AsyncRead for Pieces {
    fn poll_read(mut self: Pin<&mut Self>, _: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        if let Some(piece) = self.0.find(|p| !p.is_empty()) {
            buf.put_slice(&piece);
        }
        Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn conversations_go_the_same_way() {
    let mut rows = Vec::new();
    for talk in saved("talks.json") {
        let called = Mutex::new(Value::Null);
        let about = About { name: "Test Name".into(), id: "test-id".into(), version: "1.2.3".into() };
        let mcp = Mcp::new(about, async |client: String, tool: String, args: Value| {
            *called.lock().unwrap() = json!([client, tool, args]);
            match args["fail"].as_str() {
                Some(words) => Err(Fault::new(Kind::Other, words)),
                None => Ok(serde_json::from_value::<Answer>(args["answer"].clone()).unwrap_or_default()),
            }
        });
        for r in talk.as_array().unwrap() {
            *called.lock().unwrap() = Value::Null;
            let message = r[0].as_str().unwrap();
            let reply = mcp.handle(&serde_json::from_str(message).unwrap()).await;
            let reply: Value = serde_json::from_str(&as_the_original(&json!(reply).to_string())).unwrap();
            rows.push((message.to_owned(), json!([reply, *called.lock().unwrap()]), json!([r[1], r[2]])));
        }
    }
    compare(rows);
}

#[tokio::test]
async fn lines_are_cut_in_the_same_places() {
    let mut rows = Vec::new();
    for r in saved("lines.json") {
        let bytes = |hex: &str| (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let pieces: Vec<_> = r[0].as_array().unwrap().iter().map(|p| bytes(p.as_str().unwrap())).collect();
        let (mut lines, mut got) = (Lines::new(Pieces(pieces.into_iter())), Vec::new());
        while let Some(line) = lines.next_line().await.unwrap() {
            got.push(line);
        }
        rows.push((r[0].to_string(), json!(got), r[1].clone()));
    }
    compare(rows);
}

#[tokio::test]
async fn a_line_without_an_end_is_stopped() {
    let mut lines = Lines::new(tokio::io::repeat(b'a')).at_most(1_000_000);
    assert!(lines.next_line().await.is_err() && lines.next_line().await.is_err());
    let text = format!("{}\n{}\n", "b".repeat(1000), "c".repeat(1001));
    let mut lines = Lines::new(text.as_bytes()).at_most(1000);
    assert_eq!(lines.next_line().await.unwrap().map(|l| l.len()), Some(1000));
    assert!(lines.next_line().await.is_err());
}

/// Small pieces of one long line, and very many short lines at once: both would take minutes if every piece started over.
#[tokio::test]
async fn long_and_many_lines_take_no_longer_than_they_are() {
    let began = std::time::Instant::now();
    let pieces: Vec<_> = (0..100_000).map(|_| vec![b'x'; 100]).chain([vec![b'\n']]).collect();
    assert_eq!(Lines::new(Pieces(pieces.into_iter())).next_line().await.unwrap().unwrap().len(), 10_000_000);
    let many = "1\n".repeat(1_000_000);
    let (mut lines, mut n) = (Lines::new(many.as_bytes()), 0);
    while lines.next_line().await.unwrap().is_some() {
        n += 1;
    }
    assert_eq!(n, 1_000_000);
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

#[test]
fn answers_travel_as_the_original_writes_them() {
    let all = Answer { text: "a".into(), outside: Some("b".into()), image: Some("c".into()), is_error: true };
    assert_eq!(json!(all).to_string(), r#"{"text":"a","outside":"b","image":"c","isError":true}"#);
    assert_eq!(json!(Answer::text("a")).to_string(), r#"{"text":"a"}"#);
    assert_eq!(serde_json::from_str::<Answer>(r#"{"id":4,"text":"a","isError":true}"#).unwrap(), Answer::error("a"));
}
