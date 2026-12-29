//! Hiding secrets.
mod golden;
use golden::{compare, saved};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use tools::{
    redact::{clean_url, redact, start, tidy},
    tell::visible,
};

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn hides_what_the_original_hides() {
    compare(saved("redact.json").into_iter().map(|r| (r[0].to_string(), json!(redact(text(&r[0]))), r[1].clone())));
}

#[test]
fn long_texts_are_cut_where_the_original_cuts() {
    compare(saved("start.json").into_iter().map(|r| {
        let most = r[1].as_u64().unwrap() as usize;
        (format!("{} {most}", r[0]), json!(start(text(&r[0]), most)), r[2].clone())
    }));
    compare(saved("long.json").into_iter().map(|r| {
        let t = text(&r[0]).repeat(r[1].as_u64().unwrap() as usize) + text(&r[2]);
        let units: Vec<u16> = redact(&t).encode_utf16().collect();
        let part = |from: usize, to: usize| String::from_utf16_lossy(&units[from..to]);
        (format!("{} times {}", r[1], r[0]), json!([r[0], r[1], r[2], units.len(), part(0, 50), part(units.len() - 50, units.len())]), r.clone())
    }));
}

#[test]
fn takes_out_the_same_unseen_characters() {
    compare(saved("tidy.json").into_iter().map(|r| (r[0].to_string(), json!(tidy(text(&r[0]))), r[1].clone())));
    // Every character there is, in one text.
    let read = |r: Value| serde_json::from_value::<Vec<(u32, u32)>>(r[1].clone()).unwrap().into_iter().flat_map(|(a, b)| a..=b).collect();
    let unseen: Vec<HashSet<u32>> = saved("unseen.json").into_iter().map(read).collect();
    let hit = |list: usize, c: char| unseen[list].contains(&c.into());
    let all: String = ('\0'..=char::MAX).collect();
    let kept = |c: &char| !hit(0, *c);
    let shown = |c: char| if hit(1, c) { format!("⟨{:x}⟩", u32::from(c)) } else { c.into() };
    for (got, want) in [(tidy(&all), all.chars().filter(kept).collect::<String>()), (visible(&all), all.chars().map(shown).collect())] {
        let first = got.chars().zip(want.chars()).find(|(a, b)| a != b).map(|(a, b)| format!("{a:?} here, {b:?} in the original"));
        assert!(got == want, "the first difference: {first:?}");
    }
}

#[test]
fn addresses_lose_their_secrets_in_the_same_way() {
    compare(saved("clean-urls.json").into_iter().map(|r| (r[0].to_string(), json!(clean_url(text(&r[0]))), r[1].clone())));
}

/// What a hostile page would write to keep us busy. Work that grows with the square of the length would take minutes here.
#[test]
fn no_text_takes_longer_than_it_is_long() {
    let pieces = [
        "ey\u{4a}-",
        "ey\u{4a}aaaaaaaa.",
        "ey\u{4a}aaaaaaaa.bbbbbbbb.",
        "a-",
        "token",
        "token ",
        "token\u{a0}",
        "token = ",
        "token=abcd ",
        "sid",
        "api_",
        "one_time_",
        "s\u{6b}-",
        "s\u{6b}-aaaaaaaaaaaa ",
        "-----BEGIN ",
        "-----BEGIN A",
        "-----BEGIN PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY----------END ",
        "Bearer ",
        "Bearer  \n",
        "://a:",
        "://a:b",
        "://",
        "a:b@",
        "://a:b@",
        "=",
        "\"",
        "😀",
        "é",
        "\u{200b}",
        "a",
        " ",
        ".",
        "-",
        "_",
    ];
    for piece in pieces {
        let t = piece.repeat(200_000 / piece.len());
        let began = Instant::now();
        let _ = (redact(&t), tidy(&t), clean_url(&t), clean_url(&format!("https://h/{t}?{t}#{t}")));
        assert!(began.elapsed() < Duration::from_secs(6), "{piece:?} took {:?}", began.elapsed());
    }
    // Every name comes once, so none of them may be looked for in all the others.
    let many: String = (0..50_000).map(|n| format!("token{n}=1&")).collect();
    let began = Instant::now();
    assert!(clean_url(&format!("https://h/?{many}")).ends_with("&token49999=hidden"));
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
}
