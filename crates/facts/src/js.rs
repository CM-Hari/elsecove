//! The few places where JavaScript and Rust read the same text or number differently. The original is JavaScript, and its answers are kept.
use regex::Regex;
use serde::{Serialize, Serializer};
use serde_json::{Number, Value};
use std::time::{SystemTime, UNIX_EPOCH};

/// What `\s` matches, for use between the brackets of a pattern. Rust's own idea has U+0085 in it and lacks U+FEFF.
const SPACE: &str = r"\t-\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
/// What `.` does not match, and what ends a line for `^` and `$` in a pattern with the flag `m`.
const LINE_ENDS: &str = r"\n\r\u{2028}\u{2029}";

pub fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// Makes a pattern out of the original's own text. `\s`, `\d` and `.` mean something else to the regex crate, so they are written out.
/// There is no flag `i`: to Rust the sign for kelvin is a k as well. Compare small letters instead.
pub fn pattern(text: &str) -> Regex {
    let (mut out, mut chars, mut listed) = (String::new(), text.chars(), false); // listed: between [ and ]
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('s') if listed => out.push_str(SPACE),
                Some('s') => out.push_str(&format!("[{SPACE}]")),
                Some('d') if listed => out.push_str("0-9"),
                Some('d') => out.push_str("[0-9]"),
                Some(c) => out.extend(['\\', c]),
                None => {}
            },
            '.' if !listed => out.push_str(&format!("[^{LINE_ENDS}]")),
            c => {
                listed = c == '[' || (listed && c != ']');
                out.push(c);
            }
        }
    }
    Regex::new(&out).expect("one of our own patterns")
}

/// The same for a pattern that starts with `^` and has the flag `m`: it may begin after any end of a line.
pub fn line_pattern(text: &str) -> Regex {
    pattern(&format!("(?:^|[{LINE_ENDS}]){text}"))
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text.trim().split(/\s+/)`. A text without a word gives one empty word.
pub fn words(text: &str) -> Vec<&str> {
    let text = trim(text);
    if text.is_empty() { vec![""] } else { text.split(is_space).filter(|w| !w.is_empty()).collect() }
}

/// `text.length`: in units of UTF-16, so an emoji counts as two.
pub fn length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// `text.slice(0, most)`. Where the cut falls inside a character, the half that JavaScript keeps becomes U+FFFD.
pub fn cut(text: &str, most: usize) -> String {
    let mut left = most;
    for (at, c) in text.char_indices() {
        if c.len_utf16() > left {
            return format!("{}{}", &text[..at], if left > 0 { "\u{fffd}" } else { "" });
        }
        left -= c.len_utf16();
    }
    text.into()
}

/// `Number(text)`. Rust also reads `inf` and `nan`, and does not know `0x10`.
pub fn number(text: &str) -> f64 {
    let text = trim(text);
    let base = |start: [&str; 2]| start.iter().find_map(|s| text.strip_prefix(s)).filter(|t| !t.is_empty());
    if let Some(t) = base(["0x", "0X"]) {
        return digits(t, 4);
    }
    if let Some(t) = base(["0o", "0O"]) {
        return digits(t, 3);
    }
    if let Some(t) = base(["0b", "0B"]) {
        return digits(t, 1);
    }
    match text {
        "" => 0.0,
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        t if t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) => t.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// Reads digits that stand for `bits` bits each. What does not fit any more only decides how the number is rounded.
fn digits(text: &str, bits: u32) -> f64 {
    let (mut top, mut more, mut rest) = (0u64, 0i32, false);
    for c in text.chars() {
        let Some(d) = c.to_digit(1 << bits) else { return f64::NAN };
        if top >> (64 - bits) == 0 {
            top = top << bits | u64::from(d);
        } else {
            more = more.saturating_add(bits as i32);
            rest |= d != 0;
        }
    }
    (top | u64::from(rest)) as f64 * 2f64.powi(more)
}

/// How many bytes at the start of a text are digits.
fn run(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// `parseFloat(text)`: as much of the start as is a number.
pub fn parse_float(text: &str) -> f64 {
    let text = text.trim_start_matches(is_space);
    let sign = usize::from(text.starts_with(['+', '-']));
    let body = &text[sign..];
    if body.starts_with("Infinity") {
        return if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let mut end = run(body);
    let mut seen = end;
    if body[end..].starts_with('.') {
        let after = run(&body[end + 1..]);
        seen += after;
        end += 1 + after;
    }
    if seen == 0 {
        return f64::NAN;
    }
    if body[end..].starts_with(['e', 'E']) {
        let power = 1 + usize::from(body[end + 1..].starts_with(['+', '-']));
        let after = run(&body[end + power..]);
        end += if after > 0 { power + after } else { 0 };
    }
    text[..sign + end].parse().unwrap_or(f64::NAN)
}

/// `parseInt(text)`: whole digits at the start, or a hexadecimal number behind `0x`.
pub fn parse_int(text: &str) -> f64 {
    let text = text.trim_start_matches(is_space);
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let size = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        Some(hex) => match hex.bytes().take_while(u8::is_ascii_hexdigit).count() {
            0 => f64::NAN,
            n => digits(&hex[..n], 4),
        },
        None => body[..run(body)].parse().unwrap_or(f64::NAN),
    };
    if text.starts_with('-') { -size } else { size }
}

/// `n || 0`
pub fn or_zero(n: f64) -> f64 {
    if n.is_nan() { 0.0 } else { n }
}

/// `!!n`
pub fn truthy(n: f64) -> bool {
    !n.is_nan() && n != 0.0
}

/// `Math.min(most, Math.max(least, n))`. Rust's own `min` and `max` would hide something that is not a number.
pub fn within(least: f64, n: f64, most: f64) -> f64 {
    if n.is_nan() { n } else { n.max(least).min(most) }
}

/// `Math.round(n)`: a half goes up, also below zero.
pub fn round(n: f64) -> f64 {
    let down = n.floor();
    if n - down >= 0.5 { down + 1.0 } else { down }
}

/// A number the way JavaScript writes it: `1e21` as `1e+21`.
pub fn number_text(n: f64) -> String {
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if n == 0.0 {
        return "0".into(); // also for the zero below zero
    }
    if n.is_nan() || (1e-6..1e21).contains(&n.abs()) {
        return n.to_string();
    }
    let text = format!("{n:e}");
    if n.abs() < 1.0 { text } else { text.replace('e', "e+") }
}

/// `Date.now()`
pub fn date_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// A number in JSON, written without `.0` when it is whole. What is not a number becomes null, as in `JSON.stringify`.
pub fn json(n: f64) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.0; // up to here every whole number has a place of its own
    if n.fract() == 0.0 && n.abs() <= EXACT { Value::from(n as i64) } else { Number::from_f64(n).map_or(Value::Null, Value::Number) }
}

/// `json`, for the fields of a struct.
pub fn write<S: Serializer>(n: &f64, s: S) -> Result<S::Ok, S::Error> {
    json(*n).serialize(s)
}

/// `json`, for fields that can be null.
pub fn write_some<S: Serializer>(n: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    n.map(json).serialize(s)
}

/// `json`, for lists.
pub fn write_all<S: Serializer>(list: &[f64], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(list.iter().copied().map(json))
}

/// A number as a port, if it can be one.
pub fn port(n: f64) -> Option<u16> {
    (n.fract() == 0.0 && (0.0..=65535.0).contains(&n)).then_some(n as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(text: &str) -> Vec<Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reads_numbers_and_spaces_like_javascript() {
        for row in saved(include_str!("../tests/golden/numbers.json")) {
            let text = row[0].as_str().unwrap();
            let got = [number(text), parse_float(text), parse_int(text)].map(number_text);
            assert_eq!(got, [1, 2, 3].map(|i| row[i].as_str().unwrap()), "{text:?}");
            assert_eq!((trim(text), Value::from(words(text))), (row[4].as_str().unwrap(), row[5].clone()), "{text:?}");
        }
    }

    #[test]
    fn rounds_like_javascript() {
        for row in saved(include_str!("../tests/golden/round.json")) {
            assert_eq!(number_text(round(number(row[0].as_str().unwrap()))), row[1].as_str().unwrap(), "{}", row[0]);
        }
    }

    #[test]
    fn cuts_text_like_javascript() {
        assert_eq!([0, 1, 2, 3, 4, 9].map(|n| cut("a😀b", n)), ["", "a", "a\u{fffd}", "a😀", "a😀b", "a😀b"]);
        assert_eq!((length("a😀b"), length("é用")), (4, 2));
    }

    #[test]
    fn writes_numbers_that_the_screens_can_read() {
        let texts = [3000.0, -0.0, 0.1, f64::NAN, f64::INFINITY, 1e15, 4e9 + 0.5].map(|n| json(n).to_string());
        assert_eq!(texts, ["3000", "0", "0.1", "null", "null", "1000000000000000", "4000000000.5"]);
        assert_eq!([0.0, 65535.0, 65536.0, -1.0, 1.5, f64::NAN].map(port), [Some(0), Some(65535), None, None, None, None]);
    }
}
