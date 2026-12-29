//! What a typed address means, and what may be sent to a search engine.
mod golden;
use golden::{compare, saved};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tools::{
    address::{ENGINES, is_local, is_search, may_suggest, port_of, pretty, site, to_url},
    search::{suggest_url, suggestions},
};

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn what_is_typed_means_the_same() {
    compare(saved("address.json").into_iter().map(|r| {
        let t = text(&r[0]);
        (r[0].to_string(), json!([t, to_url(t, "duckduckgo"), is_search(t), may_suggest(t)]), r.clone())
    }));
}

#[test]
fn addresses_are_shown_the_same() {
    compare(saved("url-facts.json").into_iter().map(|r| {
        let u = text(&r[0]);
        (r[0].to_string(), json!([u, is_local(u), port_of(u), pretty(u), site(u)]), r.clone())
    }));
}

#[test]
fn engines_and_their_suggestions_are_the_originals() {
    compare(saved("engines.json").into_iter().zip(ENGINES).map(|(want, e)| {
        let got = json!({ "id": e.id, "name": e.name, "url": e.url, "suggest": e.suggest });
        (e.id.to_owned(), got, want)
    }));
    compare(saved("suggestions.json").into_iter().map(|r| {
        let hex = text(&r[4]);
        let body: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let status = r[3].as_u64().unwrap() as u16;
        (
            format!("{} {} {}", r[2], r[3], String::from_utf8_lossy(&body)),
            json!([suggest_url(text(&r[0]), text(&r[1])), suggestions(status, text(&r[2]), &body)]),
            json!([r[5], r[6]]),
        )
    }));
}

#[test]
fn only_what_reads_like_a_search_is_sent_while_you_type() {
    let github = format!("ghp{}{}", "_", "a1B2".repeat(9));
    let amazon = format!("AKI{}{}", "A", "IOSFODNN7EXAMPLE");
    let long = "x".repeat(40);
    for yes in ["how to center a div", "c++ vector sort", "node.js streams", "error 404 nginx", "Kubernetes ingress"] {
        assert!(may_suggest(yes), "{yes} should be asked");
    }
    for no in [
        "root@shop",
        "ssh root@10.0.0.4",
        "ping 10.0.0.4",
        "my-server:8080/x",
        "shop.internal down",
        "/etc/passwd",
        "~/.ssh/id_ed25519",
        "C:\\Users\\ana",
        "localhost:3000/a?token=b",
        &amazon,
        &github,
        &long,
    ] {
        assert!(!may_suggest(no), "{no} should stay here");
    }
}

/// Different from the original on purpose: Node lets a name through that starts with `xn--` but cannot be decoded, the web standard does not.
#[test]
fn names_that_cannot_be_decoded_are_no_addresses() {
    for name in ["xn--zzzz.de", "xn--a.com", "xn--127.0.0.1.local"] {
        assert!(is_search(name) && !is_local(&format!("https://{name}/")), "{name}");
    }
    assert_eq!(to_url("https://xn--a", "google"), None);
    assert_eq!(to_url("xn--mnchen-3ya.de", "google").as_deref(), Some("https://xn--mnchen-3ya.de/"));
}

#[test]
fn long_nonsense_is_read_quickly() {
    let began = Instant::now();
    for piece in ["a", "a.", ":", "[", "1.", "http://", "@", "a@", "/", "é", " ", "a ", "%"] {
        let t = piece.repeat(300_000 / piece.len());
        let _ = (to_url(&t, "google"), is_search(&t), may_suggest(&t), is_local(&t), pretty(&t), site(&t));
        let u = format!("https://{t}");
        let _ = (to_url(&u, "google"), is_local(&u), pretty(&u), site(&u));
    }
    assert!(began.elapsed() < Duration::from_secs(60), "{:?}", began.elapsed());
}
