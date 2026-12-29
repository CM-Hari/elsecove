//! The few places where JavaScript and Rust read the same text differently. The original is JavaScript, and its answers are kept.
//!
//! JavaScript counts text in UTF-16 units, so an emoji counts as two. A cut can fall between those two; what is left of the character
//! is then written as U+FFFD, which is also what the original's half becomes as soon as it is written to a file or a socket.
use regex::Regex;
use serde::Serializer;
use serde_json::{Map, Number, Value};

/// What `\s` and `trim` take for a space. Rust's own idea has U+0085 in it and lacks U+FEFF.
pub fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// The same, for use between the brackets of a `pattern`.
const SPACE: &str = r"\t-\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

/// Characters nobody can see, for use between the brackets of a pattern: codes that steer a terminal or the direction of text, private ones, and
/// numbers that stand for no character. `regex` still goes by Unicode 16, so what version 17 added is named here; see `UNICODE_17`.
const UNSEEN: &str = r"\x00-\x1f\x7f-\x9f\p{Cf}\p{Co}\p{Default_Ignorable_Code_Point}[\p{Cn}--[UNICODE_17]]";

/// Without these, a text in one of the newer scripts would lose its letters. Once `regex` knows them the list does no harm and can go.
const UNICODE_17: &str = r"\x{88f}\x{c5c}\x{cdc}\x{1acf}-\x{1add}\x{1ae0}-\x{1aeb}\x{20c1}\x{2b96}\x{a7ce}\x{a7cf}\x{a7d2}\x{a7d4}\x{a7f1}\x{fbc3}-\x{fbd2}\x{fd90}\x{fd91}\x{fdc8}-\x{fdce}\x{10940}-\x{10959}\x{10ec5}-\x{10ec7}\x{10ed0}-\x{10ed8}\x{10efa}\x{10efb}\x{11b60}-\x{11b67}\x{11db0}-\x{11ddb}\x{11de0}-\x{11de9}\x{16ea0}-\x{16eb8}\x{16ebb}-\x{16ed3}\x{16ff2}-\x{16ff6}\x{187f8}-\x{187ff}\x{18d09}-\x{18d1e}\x{18d80}-\x{18df2}\x{1ccfa}-\x{1ccfc}\x{1ceba}-\x{1ced0}\x{1cee0}-\x{1cef0}\x{1e6c0}-\x{1e6de}\x{1e6e0}-\x{1e6f5}\x{1e6fe}\x{1e6ff}\x{1f6d8}\x{1f777}-\x{1f77a}\x{1f8d0}-\x{1f8d8}\x{1fa54}-\x{1fa57}\x{1fa8a}\x{1fa8e}\x{1fac8}\x{1facd}\x{1faea}\x{1faef}\x{1fbfa}\x{2b73a}-\x{2b73f}\x{2cea2}-\x{2cead}\x{323b0}-\x{33479}";

/// Builds one of our own patterns, with the words SPACE and UNSEEN in it replaced. Every pattern is used by a test, so a mistake never reaches the app.
pub fn pattern(text: &str) -> Regex {
    let text = text.replace("SPACE", SPACE).replace("UNSEEN", UNSEEN).replace("UNICODE_17", UNICODE_17);
    Regex::new(&text).unwrap_or_else(|e| panic!("{e}"))
}

/// The characters that `.` does not match and that end a line for `$`.
pub fn ends_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// What `\w` matches.
pub fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text.length`
pub fn length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// `text.length > most`, without counting further than needed.
pub fn longer(text: &str, most: usize) -> bool {
    // One byte is never more than one unit, so a text with few bytes needs no counting.
    text.len() > most && text.chars().try_fold(0, |n, c| Some(n + c.len_utf16()).filter(|&n| n <= most)).is_none()
}

/// `text.slice(0, most)`
pub fn cut(text: &str, most: usize) -> String {
    let mut left = most;
    for (at, c) in text.char_indices() {
        if c.len_utf16() > left {
            let half = if left > 0 { "\u{fffd}" } else { "" };
            return format!("{}{half}", &text[..at]);
        }
        left -= c.len_utf16();
    }
    text.to_owned()
}

/// `String(value)`
pub fn string(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number_text(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(list) => list.iter().map(|v| if v.is_null() { String::new() } else { string(v) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// A number the way JavaScript writes it: `1e21` as `1e+21`, `0.0000001` as `1e-7`, and no `.0` behind whole numbers.
pub fn number_text(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    if !n.is_finite() {
        return if n.is_nan() {
            "NaN".into()
        } else if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if (1e-6..1e21).contains(&n.abs()) {
        return n.to_string();
    }
    let text = format!("{n:e}");
    if n.abs() < 1.0 { text } else { text.replace('e', "e+") }
}

/// `if (value)`
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// A number in JSON, written without `.0` when it is whole. What is not a number becomes null, as in `JSON.stringify`.
pub fn number(n: f64) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.0; // up to here every whole number has a place of its own
    if n.fract() == 0.0 && n.abs() <= EXACT {
        return Value::from(n as i64);
    }
    // Above that JavaScript fills up with zeros, and so does this. Only from 1e21 on it writes `1e+21` where this says `1e21`, the same number.
    let filled = if n.fract() == 0.0 { number_text(n).parse::<i64>().ok() } else { None };
    filled.map(Value::from).or_else(|| Number::from_f64(n).map(Value::Number)).unwrap_or(Value::Null)
}

/// `number`, for the fields of a struct.
pub fn write<S: Serializer>(n: &f64, s: S) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&number(*n), s)
}

/// `number`, for fields that may be missing.
pub fn write_some<S: Serializer>(n: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&n.map(number), s)
}

/// `{ ...under, ...over }`: a key that both have keeps its place and gets the later value.
pub fn spread(under: Value, over: Value) -> Map<String, Value> {
    let mut all = match under {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    if let Value::Object(m) = over {
        all.extend(m);
    }
    all
}
