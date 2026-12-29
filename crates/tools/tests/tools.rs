//! The tools for AI, and what they say about wrong arguments.
mod golden;
use golden::{as_the_original, compare, saved};
use serde_json::{Value, json};
use tools::tools::{instructions, tools, wrong};

#[test]
fn tools_are_the_originals() {
    let want = saved("tools.json");
    assert_eq!(tools().iter().map(|t| t.name).collect::<Vec<_>>(), want.iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>());
    compare(want.into_iter().zip(tools()).map(|(want, got)| {
        let got = as_the_original(&json!(got).to_string());
        (want["name"].to_string(), serde_json::from_str(&got).unwrap(), want)
    }));
}

#[test]
fn wrong_arguments_get_the_same_words() {
    compare(saved("wrong.json").into_iter().map(|r| {
        let (name, args) = (r[0].as_str().unwrap(), r[1].as_str().unwrap());
        let got = wrong(name, &serde_json::from_str(args).unwrap()).map(|w| as_the_original(&w));
        (format!("{name} {args}"), json!(got), r[2].clone())
    }));
}

#[test]
fn every_tool_is_well_described() {
    for t in tools() {
        assert!(t.description.ends_with('.'), "{}: the description is a sentence", t.name);
        assert!(!(t.annotations.read_only_hint && t.annotations.destructive_hint), "{}: it cannot be both harmless and not", t.name);
        for (key, p) in t.input_schema["properties"].as_object().unwrap() {
            assert!(["string", "boolean", "integer", "number"].iter().any(|k| p["type"] == *k), "{} {key}: `wrong` does not know this type", t.name);
        }
        for r in t.input_schema["required"].as_array().unwrap() {
            assert!(t.input_schema["properties"].get(r.as_str().unwrap()).is_some(), "{}: {r} is required but not described", t.name);
        }
    }
}

#[test]
fn deep_and_odd_arguments_are_only_refused() {
    let deep = (0..120).fold(Value::Null, |v, _| json!([v])); // serde_json reads nothing deeper than this
    assert_eq!(wrong("click", &json!({ "ref": deep })), Some("ref must be a string.".into()));
    assert!(instructions("Test Name").starts_with("Test Name is the person's browser"));
}
