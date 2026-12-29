//! Finds the line you wrote behind a line the browser ran. Reads version 3 source maps, inline or beside the script.
//!
//! A map comes from a website and may say anything. Like the original this counts in floating point numbers, so that odd offsets lead to the same
//! place, and to no error. Where the original stopped with an error, the answer is None.
use crate::js::{self, ends_line, is_word};
use serde::Serialize;
use serde_json::Value;

/// A place in a file, counted from 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Original {
    pub file: String,
    #[serde(serialize_with = "js::write")]
    pub line: f64,
    #[serde(serialize_with = "js::write")]
    pub column: f64,
}

/// `line` and `column` count from 1, as in an error message.
pub fn original(map: &Value, line: f64, column: f64) -> Option<Original> {
    let (mut map, mut line, mut column) = (map, line, column);
    // A map can be made of sections, each with a map of its own that starts somewhere else.
    while let Some(sections) = map.get("sections").and_then(Value::as_array) {
        let section = section(sections, line, column)?;
        let (from, same) = (section.line, section.exact == Some(line - 1.0));
        column = if same { column - section.column } else { column };
        line -= from;
        map = section.map?;
    }
    let map = map.as_object()?;
    let text = map.get("mappings").filter(|m| !m.is_null()).map(js::string).unwrap_or_default();
    let place = place(&text, line, column)?;
    let file = map.get("sources").and_then(|s| at(s, place.src)).filter(|f| js::truthy(f))?;
    let (file, root) = (js::string(file), map.get("sourceRoot").filter(|r| js::truthy(r)));
    let file = match root {
        Some(root) if !is_absolute(&file) => {
            let root = root.as_str()?;
            format!("{}/{file}", root.strip_suffix('/').unwrap_or(root))
        }
        _ => file,
    };
    Some(Original { file, line: place.row + 1.0, column: place.col + 1.0 })
}

struct Section<'a> {
    line: f64,
    /// The line if it is really a number and not something that only reads like one.
    exact: Option<f64>,
    column: f64,
    map: Option<&'a Value>,
}

/// The last section that starts at or before this place.
fn section(sections: &[Value], line: f64, column: f64) -> Option<Section<'_>> {
    for s in sections.iter().rev() {
        let offset = s.get("offset").filter(|o| !o.is_null())?;
        let (from, exact) = (offset.get("line").map_or(f64::NAN, to_number), offset.get("line").and_then(Value::as_f64));
        let start = offset.get("column").map_or(f64::NAN, to_number);
        if from < line - 1.0 || (exact == Some(line - 1.0) && start <= column - 1.0) {
            return Some(Section { line: from, exact, column: start, map: s.get("map").filter(|m| js::truthy(m)) });
        }
    }
    None
}

struct Place {
    src: f64,
    row: f64,
    col: f64,
}

/// Follows the mappings up to the wanted line. Every number in them says how much has changed since the one before.
fn place(mappings: &str, line: f64, column: f64) -> Option<Place> {
    let rows = 1 + mappings.bytes().filter(|b| *b == b';').count();
    if line > rows as f64 {
        return None;
    }
    let (mut src, mut row, mut col, mut best) = (0.0, 0.0, 0.0, None);
    for (l, text) in mappings.split(';').enumerate().take_while(|(l, _)| (*l as f64) < line) {
        let mut across = 0.0;
        for piece in text.split(',').filter(|p| !p.is_empty()) {
            let (n, all) = numbers(piece);
            across += n[0];
            if !all {
                continue;
            }
            (src, row, col) = (src + n[1], row + n[2], col + n[3]);
            if l as f64 == line - 1.0 && (across <= column - 1.0 || best.is_none()) {
                best = Some(Place { src, row, col });
            }
        }
    }
    best
}

/// The first four numbers of a piece, and whether there are that many. Nothing after them is needed. A missing one is NaN, as in the original.
fn numbers(piece: &str) -> ([f64; 4], bool) {
    let (mut out, mut found, mut n, mut scale) = ([f64::NAN; 4], 0, 0.0, 1.0);
    for b in piece.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => break,
        };
        n += f64::from(v & 31) * scale;
        if v & 32 > 0 {
            scale *= 32.0;
            continue;
        }
        out[found] = if n % 2.0 == 1.0 { -(n / 2.0).floor() } else { n / 2.0 };
        found += 1;
        if found == 4 {
            return (out, true);
        }
        (n, scale) = (0.0, 1.0);
    }
    (out, false)
}

/// `list[index]`, also where the list is an object or a text.
fn at(list: &Value, index: f64) -> Option<&Value> {
    let whole = index >= 0.0 && index.fract() == 0.0 && index < 4_294_967_295.0;
    match list {
        Value::Array(list) if whole => list.get(index as usize),
        Value::Object(map) => map.get(&js::number_text(index)),
        _ => None,
    }
}

/// `Number(value)`, for the kinds of value that JSON has.
fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Object(_) => f64::NAN,
        Value::String(_) | Value::Array(_) => {
            let text = js::string(value);
            let text = js::trim(&text);
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            match digits {
                "" if text.is_empty() => 0.0,
                "Infinity" => text.replace("Infinity", "inf").parse().unwrap_or(f64::NAN),
                d if d.starts_with(|c: char| c.is_ascii_digit() || c == '.') => text.parse().unwrap_or(f64::NAN),
                _ => f64::NAN,
            }
        }
    }
}

/// Has a scheme or starts at the root, so `sourceRoot` does not go in front.
fn is_absolute(file: &str) -> bool {
    let scheme = file.bytes().take_while(|b| is_word(*b) || b"+.-".contains(b)).count();
    file.starts_with('/') || (scheme > 0 && file.as_bytes().get(scheme) == Some(&b':'))
}

/// Where the map of a script is. The last one counts. A map written into the script itself can be megabytes long, so it is found from the end and
/// not by trying every place.
pub fn map_url(code: &str) -> Option<&str> {
    const MARK: &str = "sourceMappingURL=";
    let rest = &code[code.rfind(MARK)? + MARK.len()..];
    let end = rest.find(|c| js::is_space(c) || matches!(c, '\'' | '"' | '`')).unwrap_or(rest.len());
    Some(&rest[..end]).filter(|u| !u.is_empty())
}

/// `webpack://app/./src/x.tsx?1a2b` and friends are all `src/x.tsx` to the person who wrote it. None if the name has a `%` that means nothing.
pub fn plain_file(file: &str) -> Option<String> {
    let whole = decode(file)?;
    let mut f = whole.as_str();
    let mut root = "";
    for scheme in ["webpack-internal", "webpack", "turbopack", "rsc", "vite", "file"] {
        if let Some(rest) = f.strip_prefix(scheme).and_then(|r| r.strip_prefix("://")) {
            f = rest.strip_prefix('/').unwrap_or(rest);
            root = if scheme == "file" { "/" } else { "" };
            break;
        }
    }
    let joined = format!("{root}{f}");
    let mut f = joined.as_str();
    f = f.strip_prefix("[project]/").unwrap_or(f);
    // the name of the app, in front of `/./`
    f = f.split_once('/').and_then(|(_, rest)| rest.strip_prefix("./")).unwrap_or(f);
    f = f.strip_prefix("./").unwrap_or(f);
    // a layer, such as `(rsc)/`
    if let Some((layer, rest)) = f.strip_prefix('(').and_then(|r| r.split_once(")/"))
        && !layer.is_empty()
        && layer.bytes().all(|b| is_word(b) || b == b'-')
    {
        f = rest.strip_prefix("./").unwrap_or(rest);
    }
    let kept = match f.strip_prefix("/@fs/") {
        Some(rest) => format!("/{rest}"),
        None => f.to_owned(),
    };
    // `.*$` in the original does not reach over the end of a line, so only the last line can lose its end
    let last = kept.rfind(ends_line).unwrap_or(0);
    let end = kept[last..].find(['?', '#']).map_or(kept.len(), |at| last + at);
    Some(kept[..end].to_owned())
}

/// `decodeURIComponent`
fn decode(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let mut digit = || char::from(rest.next()?).to_digit(16);
        out.push((digit()? * 16 + digit()?) as u8);
    }
    String::from_utf8(out).ok()
}
