//! Reads the answers of the original, which `make.mjs` writes down, and compares them.
#![allow(dead_code)] // each test uses some of it
use serde_json::Value;

pub fn saved(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Compares them as text, so that the order of the keys and the spelling of the numbers count too. Lists what differs, because one difference seldom comes alone.
pub fn compare(rows: impl IntoIterator<Item = (String, Value, Value)>) {
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (what, got, want) in rows {
        n += 1;
        let (got, want) = (got.to_string(), want.to_string());
        if got != want {
            wrong.push(format!("{what}\n    here:     {got}\n    original: {want}"));
        }
    }
    println!("{n} compared");
    assert!(n > 0, "nothing was compared");
    assert!(wrong.is_empty(), "{} of {n} differ\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}

/// Takes out of a text what differs on purpose: devices that were added since, and the name of the engine.
pub fn as_the_original(text: &str) -> String {
    let known: Vec<Value> = saved("devices.json").into_iter().map(|d| d["device"]["id"].clone()).collect();
    let new = tools::devices::devices().filter(|d| !known.iter().any(|k| *k == d.id));
    let text = text.replace("The engine is always WebKit.", "The engine is always Chromium.");
    new.fold(text, |t, d| t.replace(&format!(",\"{}\"", d.id), "").replace(&format!(", {}", d.id), ""))
}
