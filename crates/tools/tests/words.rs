//! Quotes for the shell, cURL commands, and addresses put into words.
mod golden;
use golden::{compare, saved};
use serde_json::{Value, json};
use std::process::Command;
use tools::{
    curl::{check_request, is_filled, kept, to_curl},
    quote::{has_keys, quote},
    tell::{short, tell, visible},
};

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn quotes_are_the_originals() {
    compare(saved("quote.json").into_iter().map(|r| (r[0].to_string(), json!([r[0], quote(text(&r[0])), has_keys(text(&r[0]))]), r.clone())));
}

#[test]
fn headers_that_are_filled_in_are_the_originals() {
    compare(saved("filled.json").into_iter().map(|r| {
        let name = text(&r[0]);
        let headers = [(name.to_owned(), "v".to_owned()), ("A".to_owned(), String::new())];
        (r[0].to_string(), json!([name, is_filled(name), kept(&headers)]), r.clone())
    }));
}

/// Where the original stopped with an error of the language, not one for people, only the refusal has to be the same.
#[test]
fn requests_are_read_and_written_as_in_the_original() {
    fn told<T: serde::Serialize>(r: Result<T, base::machine::Fault>, want: &Value) -> Value {
        match r {
            Ok(v) => json!({ "ok": v }),
            Err(_) if want["no"] == "TypeError" => want.clone(),
            Err(e) => json!({ "no": e.words }),
        }
    }
    compare(saved("requests.json").into_iter().map(|r| {
        let draft: Value = serde_json::from_str(text(&r[0])).unwrap();
        (r[0].to_string(), json!([told(check_request(&draft), &r[1]), told(to_curl(&draft), &r[2])]), json!([r[1], r[2]]))
    }));
}

#[test]
fn a_payload_has_a_limit() {
    let draft = |n: usize, piece: &str| json!({ "method": "POST", "url": "http://localhost/", "body": piece.repeat(n) });
    assert!(check_request(&draft(10_000_000, "x")).is_ok() && check_request(&draft(5_000_000, "😀")).is_ok());
    for too_long in [draft(10_000_001, "x"), draft(5_000_001, "😀")] {
        assert_eq!(check_request(&too_long).unwrap_err().words, "The payload is larger than 10 MB.");
    }
}

#[test]
fn addresses_get_the_same_words() {
    compare(saved("visible.json").into_iter().map(|r| (r[0].to_string(), json!(visible(text(&r[0]))), r[1].clone())));
    let most = |r: &Value| r[1].as_u64().unwrap() as usize;
    compare(saved("short.json").into_iter().map(|r| (format!("{} {}", r[0], r[1]), json!(short(text(&r[0]), most(&r))), r[2].clone())));
    compare(saved("tell.json").into_iter().map(|r| (format!("{} {}", r[0], r[1]), json!(tell(text(&r[0]), most(&r))), r[2].clone())));
}

/// How the fish shell reads quotes, which is where the usual way of writing them goes wrong. Gives nothing if some of the text would run.
fn fish(command: &str) -> Option<String> {
    let (mut out, mut c) = (String::new(), command.chars().peekable());
    while let Some(q) = c.next() {
        let special = match q {
            '\'' => "\\'",
            '"' => "\\\"$",
            _ => return None,
        };
        loop {
            match c.next()? {
                x if x == q => break,
                '\\' if c.peek().is_some_and(|n| special.contains(*n)) => out.extend(c.next()),
                x => out.push(x),
            }
        }
    }
    Some(out)
}

/// What the shell makes of a command, or nothing if this computer does not have that shell.
fn shell(path: &str, command: &str) -> Option<Vec<u8>> {
    std::path::Path::new(path).exists().then(|| Command::new(path).args(["-c", command]).output().unwrap().stdout)
}

#[test]
fn text_stays_text_in_every_shell() {
    let names = ["a\\'; touch /tmp/x #", "it's", "b\\", "\\'", "-rf $(id) `id` !! \"q\"", "\\$HOME", "two\nlines", ""];
    let mut shells = 0;
    for name in names {
        for path in ["/bin/sh", "/bin/bash", "/bin/dash", "/bin/zsh"] {
            if let Some(out) = shell(path, &format!("printf %s {}", quote(name))) {
                assert_eq!(out, name.as_bytes(), "{path} {name:?}");
                shells += 1;
            }
        }
        assert_eq!(fish(&quote(name)).as_deref(), Some(name));
    }
    assert!(shells >= names.len() || cfg!(windows), "no shell to try it in");
    assert!(has_keys("a\u{3}b") && has_keys("a\nb") && has_keys("\u{9b}") && !has_keys("é 日本"));
}

#[test]
fn a_curl_command_carries_no_keys() {
    let body = "a\u{3}rm -rf ~\r'\\";
    let command = to_curl(&json!({ "method": "POST", "url": "http://localhost/", "headers": [["x", "y"]], "body": body })).unwrap();
    assert!(!command.chars().any(|c| c.is_control() && c != '\n'));
    let data = command.split("--data-raw ").nth(1).unwrap().split(" \\\n").next().unwrap();
    assert!(shell("/bin/bash", &format!("printf %s {data}")).is_none_or(|out| out == body.as_bytes()));
}
