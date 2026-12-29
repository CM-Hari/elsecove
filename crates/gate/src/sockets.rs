//! WebKit never sends `ws://localhost` to a proxy. So a script in each page gives such a WebSocket another name, and here that name is turned back.
//! The names end in `.invalid`, which can never lead anywhere: if one of them got past the proxy, nothing would answer.
use crate::address::unbracket;
use crate::body::Body;
use crate::head::Headers;
use crate::reply::Reply;
use base::machine::{Fault, Kind};
use std::net::Ipv4Addr;
use std::sync::LazyLock;

/// To be run in every page and every frame before their own scripts. The gate itself puts it in front of workers.
/// It gives `ws://localhost`, `ws://127.0.0.1` and `ws://[::1]` their other name, while the page goes on seeing the one it used.
pub const SCRIPT: &str = include_str!("page.js");

/// On one line, so that a worker's errors keep their line numbers.
static ONE_LINE: LazyLock<String> = LazyLock::new(|| SCRIPT.lines().map(str::trim).collect::<Vec<_>>().join(" "));

/// The same as an import. A module runs what it imports before its own first line, and libraries keep the `WebSocket` they find at that moment.
static AS_IMPORT: LazyLock<String> = LazyLock::new(|| {
    let text = ONE_LINE.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") });
    format!("import\"data:text/javascript,{}\";", text.collect::<String>())
});

/// The host this name stands for, as a web address has it. None: it is an ordinary name and stands for itself.
pub fn meant(host: &str) -> Option<String> {
    let host = unbracket(host).to_ascii_lowercase();
    match host.strip_suffix('.').unwrap_or(&host).strip_prefix("lo--")?.strip_suffix(".invalid")? {
        "localhost" => Some("localhost".into()),
        "v6" => Some("[::1]".into()),
        name => name.replace('-', ".").parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_loopback).map(|ip| ip.to_string()),
    }
}

/// Is this answer going to run as a worker?
pub fn is_worker(dest: Option<&str>) -> bool {
    matches!(dest, Some("worker" | "sharedworker" | "serviceworker"))
}

/// Asks for the script in full and as plain text, because something has to go in front of it.
pub fn ask_plainly(headers: &mut Headers) {
    for name in ["accept-encoding", "if-none-match", "if-modified-since", "if-range", "range"] {
        headers.remove(name);
    }
    headers.push("Accept-Encoding", "identity");
}

/// None: the server does not say.
fn is_script(headers: &Headers) -> Option<bool> {
    let kind = headers.text("content-type")?.to_ascii_lowercase();
    Some(kind.contains("javascript") || kind.contains("ecmascript"))
}

/// The engine may use an answer again for another purpose. The same script as a worker differs, so it has to be asked for again.
pub fn keep_apart(headers: &mut Headers) {
    if is_script(headers) == Some(true) && !headers.lists("vary", "sec-fetch-dest") {
        headers.push("Vary", "Sec-Fetch-Dest");
    }
}

/// How far to look for a "use strict", which may come after a long comment.
const LOOK: usize = 64 * 1024;

/// Puts the script in front of a worker. WebKit asks for everything a worker imports in the same way, and that can be JSON too.
pub async fn dress(mut reply: Reply) -> Result<Reply, Fault> {
    if !(200..300).contains(&reply.status) || reply.body.is_empty() || is_script(&reply.headers) == Some(false) {
        return Ok(reply);
    }
    if reply.headers.text("content-encoding").is_some_and(|e| !e.trim().eq_ignore_ascii_case("identity")) {
        // Passing it on as it is would leave its WebSockets without a way to the server, and nobody would know why.
        return Err(Fault::new(Kind::Other, "the server sent this worker compressed, although it was asked not to"));
    }
    let mut seen = Vec::new();
    let start = loop {
        match start_of(&seen) {
            Some(start) => break start,
            None if seen.len() > LOOK => break Start::Other,
            None => match reply.body.next().await {
                Some(part) => seen.extend(part?),
                None => break Start::Other,
            },
        }
    };
    reply.body.put_back(&mut seen);
    let front = match start {
        Start::Strict => format!("'use strict';{}", *ONE_LINE),
        // A page's own rules may forbid such an import, and then the whole worker would fail.
        Start::Import if !reply.headers.has("content-security-policy") => AS_IMPORT.clone(),
        _ => ONE_LINE.clone(),
    };
    reply.body = std::mem::replace(&mut reply.body, Body::empty()).with_front(front.into_bytes());
    reply.headers.remove("content-length"); // it is written from the body
    if let Some(n) = reply.body.length() {
        reply.headers.push("Content-Length", n.to_string());
    }
    Ok(reply)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// "use strict", which only counts at the very start, and something is about to be put before it.
    Strict,
    /// An import, which only a module can start with.
    Import,
    Other,
}

/// Looks past spaces and comments. None: more is needed to tell.
fn start_of(text: &[u8]) -> Option<Start> {
    let mut rest = skip_comments(text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text))?;
    let words: [(&[u8], Start); 3] = [(b"'use strict'", Start::Strict), (b"\"use strict\"", Start::Strict), (b"import", Start::Import)];
    if words.iter().any(|(w, _)| rest.len() < w.len() && w.starts_with(rest)) {
        return None;
    }
    let Some((word, start)) = words.into_iter().find(|(w, _)| rest.starts_with(w)) else { return Some(Start::Other) };
    if start == Start::Import {
        // `import(` and `import.meta` are for everybody, and `importScripts` is another word.
        let spaced = rest.get(word.len()).map(|b| b.is_ascii_whitespace() || *b == b'/')?;
        rest = skip_comments(&rest[word.len()..])?;
        let next = *rest.first()?;
        if !(b"{*'\"".contains(&next) || (spaced && (next.is_ascii_alphabetic() || b"_$".contains(&next)))) {
            return Some(Start::Other);
        }
    }
    Some(start)
}

fn skip_comments(mut rest: &[u8]) -> Option<&[u8]> {
    let after = |text: &[u8], end: &[u8]| text.windows(end.len()).position(|w| w == end).map(|i| i + end.len());
    loop {
        rest = rest.trim_ascii_start();
        if rest.starts_with(b"//") {
            rest = &rest[after(rest, b"\n")?..];
        } else if rest.starts_with(b"/*") {
            rest = &rest[2 + after(&rest[2..], b"*/")?..];
        } else {
            return if rest == b"/" { None } else { Some(rest) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_turned_back() {
        for (name, want) in [
            ("lo--localhost.invalid", Some("localhost")),
            ("LO--LOCALHOST.INVALID.", Some("localhost")),
            ("lo--127-0-0-1.invalid", Some("127.0.0.1")),
            ("lo--127-9-8-7.invalid", Some("127.9.8.7")),
            ("lo--v6.invalid", Some("[::1]")),
            ("lo--10-0-0-1.invalid", None),
            ("lo--169-254-169-254.invalid", None),
            ("lo--127-0-0.invalid", None),
            ("lo--127-0-0-256.invalid", None),
            ("lo--example-com.invalid", None),
            ("lo--.invalid", None),
            ("a.lo--localhost.invalid", None),
            ("lo--localhost.localhost", None),
            ("lo--localhost.invalid.com", None),
            ("shop.localhost", None),
            ("localhost", None),
        ] {
            assert_eq!(meant(name).as_deref(), want, "{name}");
        }
    }

    #[test]
    fn the_start_of_a_script_is_understood() {
        let long = format!("/*{}*/ \"use strict\"", "x".repeat(5000));
        for text in ["'use strict';a", "\n \"use strict\"\n", "// hi\n/* there */'use strict'", "\u{feff}'use strict'", &long] {
            assert_eq!(start_of(text.as_bytes()), Some(Start::Strict), "{text:.60}");
        }
        for text in ["import 'a'", "import\"a\"", "/* x */ import{a}from'b'", "import * as a from 'b'", "import a from 'b'", "import/**/a from 'b'"] {
            assert_eq!(start_of(text.as_bytes()), Some(Start::Import), "{text}");
        }
        for text in [
            "import('a')",
            "import ('a')",
            "import.meta.url",
            "importScripts('a')",
            "a;'use strict'",
            "('use strict')",
            "/ 2 + 3",
            "/* import a from 'b' */ let a",
            "1",
        ] {
            assert_eq!(start_of(text.as_bytes()), Some(Start::Other), "{text}");
        }
        for text in ["", "  ", "'use str", "imp", "import", "import ", "import /*", "/", "/* 'use strict'", "// a"] {
            assert_eq!(start_of(text.as_bytes()), None, "{text}");
        }
    }

    #[test]
    fn the_script_can_be_put_on_one_line() {
        assert!(SCRIPT.is_ascii(), "it is also passed on as base64");
        assert!(!ONE_LINE.contains('\n') && !SCRIPT.contains("</script"));
        let code = SCRIPT.split_once("*/").unwrap().1;
        assert!(!code.replace(":\\/\\/", "").contains("//"), "a comment to the end of the line would swallow everything after it");
        assert!(AS_IMPORT.bytes().all(|b| (b' '..0x7f).contains(&b)) && AS_IMPORT.matches('"').count() == 2);
    }
}
