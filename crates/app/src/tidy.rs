//! JSON laid out with one value on each line, as the screens do it. Long numbers are never rounded, because the text is laid out again and not rebuilt from values.

/// JSON nested further than this stays as it came: laying it out would take more room than any screen has.
const DEEP: usize = 200;

/// The next piece, from `at`. The text is known to be JSON, so a number or word simply goes on until something else begins.
fn piece(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    match b[at] {
        b'"' => {
            let mut i = at + 1;
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            (i + 1).min(b.len())
        }
        b'{' | b'}' | b'[' | b']' | b',' | b':' => at + 1,
        _ => b[at..].iter().position(|c| b" \t\r\n{}[],:\"".contains(c)).map_or(b.len(), |n| at + n),
    }
}

fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let mut at = 0;
    std::iter::from_fn(move || {
        at += text.as_bytes()[at..].iter().position(|c| !b" \t\r\n".contains(c))?;
        let from = at;
        at = piece(text, from);
        text.get(from..at)
    })
}

/// Whether the whole text is one JSON value. It keeps its own list of what is open, so it cannot be nested too deeply for it.
fn is_json(text: &str) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum Want {
        Value,
        /// A value, or the end of an empty list.
        First,
        Name,
        /// A name, or the end of an empty object.
        FirstName,
        Colon,
        /// A comma, or the end of what is open.
        More,
    }
    use Want::*;
    let (mut open, mut want) = (Vec::new(), Value);
    for p in pieces(text) {
        want = match (p, want) {
            ("{", Value | First) => {
                open.push(true);
                FirstName
            }
            ("[", Value | First) => {
                open.push(false);
                First
            }
            ("}", FirstName | More) if open.last() == Some(&true) => {
                open.pop();
                More
            }
            ("]", First | More) if open.last() == Some(&false) => {
                open.pop();
                More
            }
            (",", More) if !open.is_empty() => {
                if open.last() == Some(&true) {
                    Name
                } else {
                    Value
                }
            }
            (":", Colon) => Value,
            (_, Name | FirstName) if p.starts_with('"') && is_one(p) => Colon,
            (_, Value | First) if !matches!(p, "{" | "[" | "}" | "]" | "," | ":") && is_one(p) => More,
            _ => return false,
        };
    }
    want == More && open.is_empty()
}

/// A single text, number or word.
fn is_one(piece: &str) -> bool {
    serde_json::from_str::<serde::de::IgnoredAny>(piece).is_ok()
}

/// Nothing when it is not JSON.
pub fn tidy(text: &str) -> Option<String> {
    if !is_json(text) {
        return None;
    }
    let (mut out, mut deep, mut prev) = (String::with_capacity(text.len() * 2), 0_usize, "");
    for p in pieces(text) {
        let line = |out: &mut String, deep: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n("  ", deep));
        };
        if p == "}" || p == "]" {
            deep = deep.saturating_sub(1);
            if prev != "{" && prev != "[" {
                line(&mut out, deep);
            }
            out.push_str(p);
        } else {
            if matches!(prev, "{" | "[" | ",") {
                line(&mut out, deep);
            }
            out.push_str(if p == ":" { ": " } else { p });
            if p == "{" || p == "[" {
                deep += 1;
            }
        }
        if deep > DEEP {
            return Some(text.into());
        }
        prev = p;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn lays_out_as_the_screens_do() {
        let long = r#" {"a":[1,-2.50e+3,12345678901234567890],"b":{},"c":[],"d":"x\"{,}\\","e":[true,null,{"f":"ü"}]} "#;
        let want = "{\n  \"a\": [\n    1,\n    -2.50e+3,\n    12345678901234567890\n  ],\n  \"b\": {},\n  \"c\": [],\n  \"d\": \"x\\\"{,}\\\\\",\n  \"e\": [\n    true,\n    null,\n    {\n      \"f\": \"ü\"\n    }\n  ]\n}";
        assert_eq!(tidy(long).as_deref(), Some(want));
        assert_eq!((tidy("5").as_deref(), tidy(" \"a\" ").as_deref()), (Some("5"), Some("\"a\"")));
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(tidy(&deep).as_deref(), Some(deep.as_str()), "stays as it came");
        for no in ["", " ", "{", "{\"a\":1,}", "[1 2]", "hello", "\"\\", "{\"a\"", "1 2", "'a'", "ü"] {
            assert_eq!(tidy(no), None, "{no}");
        }
    }
}
