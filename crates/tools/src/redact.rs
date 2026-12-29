//! Takes secrets out of text before an AI tool sees it or it is written to disk. It catches the usual shapes, not every possible one.
//!
//! A page chooses how long its messages are, so nothing here may take longer than the text is long. The patterns run in linear time, whatever they are given.
use crate::js::{self, is_space, is_word, pattern};
use regex::{Captures, Regex};
use std::{collections::HashSet, sync::LazyLock};
use url::Url;

const HIDDEN: &str = "[hidden]";
const LONG: usize = 1_000_000;

// In JavaScript `\w` and `\b` know only English letters, and so does ignoring case. Hence the `-u` and the letters written out.
static SHAPES: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
    [
        (pattern(r"(?-u:\b)(?:sk|pk|rk|whsec|ghp|gho|ghu|ghs|ghr|github_pat|glpat|xox[abprs]|npm|hf|shpat)[-_][A-Za-z0-9_-]{12,}"), "[hidden]"),
        (pattern(r"(?-u:\b)(?:AKIA|ASIA)[A-Z0-9]{16}(?-u:\b)"), "[hidden]"),
        (pattern(r"(?-u:\b)AIza[A-Za-z0-9_-]{30,}"), "[hidden]"),
        (pattern(r"-----BEGIN [A-Z ]*PRIVATE KEY-----(?s:.)*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)"), "[hidden]"),
        (pattern(r"(?-u:\b)((?i-u:Bearer|Basic))[SPACE]+[A-Za-z0-9_.~+/=-]{8,}"), "$1 [hidden]"),
        (pattern(r"(://[^SPACE/:@]+:)[^SPACE/@]+@"), "$1[hidden]@"), // a name and password in front of a host
    ]
});

/// `token=`, `"password": "` and so on, and what follows. A name is only followed back 64 characters.
/// The value has at least four UTF-16 units. A character above U+FFFF counts as two, so the last group spells out every way to get to four.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    let (one, two) = (r#"[^SPACE"'&;,<>}\]\x{10000}-\x{10FFFF}]"#, r"[\x{10000}-\x{10FFFF}]");
    let four = format!(r#"(?:{two}(?:{two}|{one}(?:{two}|{one}))|{one}(?:{two}(?:{two}|{one})|{one}(?:{two}|{one}(?:{two}|{one}))))[^SPACE"'&;,<>}}\]]*"#);
    pattern(&format!(
        r#"([A-Za-z0-9_-]{{0,64}}(?i-u:token|secret|passwd|password|passphrase|api[_-]?key|apikey|access[_-]?key|private[_-]?key|session(?:id)?|sid|jwt|csrf|xsrf|credential|signature|authorization|otp|(?:auth|verification|one[_-]?time|login)[_-]?code))(["']?[SPACE]*[=:][SPACE]*["']?)({four})"#
    ))
});

/// What stands behind such a name without being a secret.
const HARMLESS: [&str; 9] = ["true", "false", "null", "undefined", "[hidden", "required", "current-password", "new-password", "one-time-code"];

pub fn redact(text: &str) -> String {
    let mut t = web_tokens(&start(text, LONG));
    for (shape, instead) in SHAPES.iter() {
        t = shape.replace_all(&t, *instead).into_owned();
    }
    let hide = |c: &Captures| if HARMLESS.iter().any(|h| c[3].eq_ignore_ascii_case(h)) { c[0].to_owned() } else { format!("{}{}{HIDDEN}", &c[1], &c[2]) };
    NAMED.replace_all(&t, hide).into_owned()
}

/// Hides JSON web tokens: `\beyJ[\w-]{8,4096}\.[\w-]{8,65536}\.[\w-]*`. Written by hand, because counting that far makes a pattern slow and huge.
fn web_tokens(text: &str) -> String {
    let b = text.as_bytes();
    let part = |b: &u8| is_word(*b) || *b == b'-';
    let end_of = |from: usize| from + b[from..].iter().take_while(|b| part(b)).count();
    let (mut out, mut done, mut at) = (String::new(), 0, 0);
    while at < b.len() {
        let head = end_of(at);
        if b.get(head) != Some(&b'.') {
            at = head + 1; // `head` is not part of a token, so nothing starts there
            continue;
        }
        let body = end_of(head + 1);
        let whole = b.get(body) == Some(&b'.') && (8..=65536).contains(&(body - head - 1));
        let starts = |i: &usize| b[*i..].starts_with(b"eyJ") && (*i == 0 || !is_word(b[*i - 1]));
        let first = (at.max(head.saturating_sub(4096 + 3))..head.saturating_sub(8 + 2)).find(starts).filter(|_| whole);
        at = match first {
            None => head + 1,
            Some(first) => {
                out.push_str(&text[done..first]);
                out.push_str(HIDDEN);
                done = end_of(body + 1);
                done
            }
        };
    }
    out.push_str(&text[done..]);
    out
}

/// The start of a long text, without the word that was cut in two: half a secret does not look like one.
pub fn start(text: &str, most: usize) -> String {
    if !js::longer(text, most) {
        return text.to_owned();
    }
    let mut t = js::cut(text, most);
    let mut left = 200; // a longer word than this is not one
    while let Some(c) = t.chars().next_back().filter(|c| left > 0 && !is_space(*c)) {
        t.pop();
        if c.len_utf16() > left {
            t.push('\u{fffd}');
            break;
        }
        left -= c.len_utf16();
    }
    t
}

static UNSEEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[UNSEEN--[\t\n]]+"));

/// Characters nobody can see can hide instructions from the person while an AI still reads them.
pub fn tidy(text: &str) -> String {
    UNSEEN.replace_all(text, "").into_owned()
}

/// Long runs of mixed letters and digits are nearly always keys, codes or reset links.
fn random(v: &str) -> bool {
    const FILES: [&str; 13] = ["js", "css", "png", "jpg", "jpeg", "svg", "woff", "woff2", "map", "ts", "tsx", "jsx", "vue"];
    let has = |f: fn(&u8) -> bool| v.as_bytes().iter().any(f);
    let file = v.rsplit_once('.').is_some_and(|(name, end)| name.contains(['-', '_', '.']) && FILES.iter().any(|f| f.eq_ignore_ascii_case(end)));
    v.len() >= 20 && v.bytes().all(|b| is_word(b) || b"~.-".contains(&b)) && has(u8::is_ascii_digit) && has(u8::is_ascii_alphabetic) && !file
}

/// `.js`, `.woff2` and so on at the end.
fn has_ending(part: &str) -> bool {
    part.rsplit_once('.').is_some_and(|(_, end)| (1..=5).contains(&end.len()) && end.bytes().all(is_word))
}

static SECRET_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u:token|secret|pass|key|session|sid|jwt|sig|auth|otp|^code$|^state$|credential)"));

/// Addresses often carry one-time codes. Names of parameters stay, so you can still tell which request it was.
pub fn clean_url(url: &str) -> String {
    let Ok(mut u) = Url::parse(url) else { return redact(url) };
    // These two fail only where there is no name or password to hide.
    if u.password().is_some_and(|p| !p.is_empty()) {
        let _ = u.set_password(Some("hidden"));
    }
    if !u.username().is_empty() {
        let _ = u.set_username("hidden");
    }
    let pairs: Vec<(String, String)> = u.query_pairs().into_owned().collect();
    let secret: HashSet<&str> = pairs.iter().filter(|(k, v)| SECRET_NAME.is_match(k) || random(v) || redact(v) != *v).map(|(k, _)| k.as_str()).collect();
    if !secret.is_empty() {
        let mut told = HashSet::new(); // a name that comes twice is written once
        let rest = pairs.iter().filter_map(|(k, v)| match secret.contains(k.as_str()) {
            false => Some((k.as_str(), v.as_str())),
            true => told.insert(k.as_str()).then_some((k.as_str(), "hidden")),
        });
        u.query_pairs_mut().clear().extend_pairs(rest);
    }
    if !u.cannot_be_a_base() && u.path().split('/').any(|p| random(p) && !has_ending(p)) {
        let path: Vec<&str> = u.path().split('/').map(|p| if random(p) && !has_ending(p) { "hidden" } else { p }).collect();
        let path = path.join("/");
        u.set_path(&path);
    }
    if let Some(hash) = u.fragment().map(|f| format!("#{f}"))
        && hash.contains(['=', ':'])
        && redact(&hash) != hash
    {
        u.set_fragment(Some("hidden"));
    }
    u.into()
}
