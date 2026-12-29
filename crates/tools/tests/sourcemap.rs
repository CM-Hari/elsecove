//! Source maps.
mod golden;
use golden::{compare, saved};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tools::sourcemap::{map_url, original, plain_file};

#[test]
fn places_are_the_originals() {
    let rows = saved("sourcemap.json").into_iter().flat_map(|r| {
        let map: Value = serde_json::from_str(r[0].as_str().unwrap()).unwrap();
        let spots = r[1].as_array().unwrap().iter();
        spots
            .map(|s| {
                let (line, column) = (s[0].as_f64().unwrap(), s[1].as_f64().unwrap());
                (format!("{line}:{column} in {}", r[0]), json!(original(&map, line, column)), s[2].clone())
            })
            .collect::<Vec<_>>()
    });
    compare(rows);
}

#[test]
fn maps_are_found_and_files_named_as_in_the_original() {
    compare(saved("map-url.json").into_iter().map(|r| (r[0].to_string(), json!(map_url(r[0].as_str().unwrap())), r[1].clone())));
    compare(saved("plain-file.json").into_iter().map(|r| (r[0].to_string(), json!(plain_file(r[0].as_str().unwrap())), r[1].clone())));
}

#[test]
fn a_hostile_map_takes_no_longer_than_it_is_long() {
    let began = Instant::now();
    for piece in ["AAAA,", ";", "g", ",", "////", "é", "AAAA;"] {
        let map = json!({ "sources": ["a"], "mappings": piece.repeat(4_000_000 / piece.len()) });
        original(&map, 5_000_000.0, 5.0);
        original(&map, f64::MAX, f64::NAN);
    }
    let sections: Vec<Value> = (0..200_000).map(|n| json!({ "offset": { "line": n, "column": 0 }, "map": { "mappings": "AAAA", "sources": ["a"] } })).collect();
    assert!(original(&json!({ "sections": sections }), 7.0, 1.0).is_some());
    let marks = "sourceMappingURL=".repeat(1_000_000);
    assert_eq!(map_url(&marks), None);
    for piece in ["%41", "./", "(a)/", "?", "a/./", "\n?"] {
        plain_file(&piece.repeat(500_000));
    }
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
}
