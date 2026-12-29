//! Search engines and their as-you-type suggestions. All of them answer in the same OpenSearch form: ["typed", ["one", "two"]].
use crate::js::is_word;
use encoding_rs::{Encoding, UTF_8};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    /// What was typed goes behind these two, through `encode`.
    pub url: &'static str,
    pub suggest: &'static str,
}

pub const ENGINES: [Engine; 4] = [
    Engine {
        id: "google",
        name: "Google",
        url: "https://www.google.com/search?q=",
        suggest: "https://suggestqueries.google.com/complete/search?client=firefox&q=",
    },
    Engine { id: "duckduckgo", name: "DuckDuckGo", url: "https://duckduckgo.com/?q=", suggest: "https://duckduckgo.com/ac/?type=list&q=" },
    Engine { id: "bing", name: "Bing", url: "https://www.bing.com/search?q=", suggest: "https://api.bing.com/osjson.aspx?query=" },
    Engine { id: "brave", name: "Brave Search", url: "https://search.brave.com/search?q=", suggest: "https://search.brave.com/api/suggest?q=" },
];

/// The engine with this id, or the first one if there is none.
pub fn engine(id: &str) -> &'static Engine {
    ENGINES.iter().find(|e| e.id == id).unwrap_or(&ENGINES[0])
}

/// The same characters stay as they are as in JavaScript's encodeURIComponent.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b.into());
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// How long to wait for suggestions. Later than this they only get in the way.
pub const PATIENCE: Duration = Duration::from_millis(2500);

/// Where to ask for suggestions. Ask through the space's own connection, without cookies, so that the engine sees the same address as the search
/// itself would. Only ask if `address::may_suggest` agrees.
pub fn suggest_url(id: &str, text: &str) -> String {
    format!("{}{}", engine(id).suggest, encode(text))
}

/// Reads the answer: at most six suggestions, and none at all if anything about it is odd.
pub fn suggestions(status: u16, content_type: &str, body: &[u8]) -> Vec<String> {
    if !(200..300).contains(&status) {
        return Vec::new();
    }
    // What the header does not say, or says wrong, is taken for what a browser would take it for.
    let encoding = charset(content_type).map_or(Some(UTF_8), |label| Encoding::for_label_no_replacement(label.as_bytes()));
    let Some(text) = encoding.map(|e| e.decode_with_bom_removal(body).0) else { return Vec::new() };
    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
    let list = answer.as_array().and_then(|a| a.get(1)).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str).take(6).map(String::from).collect()
}

/// `charset=...` in a content type.
fn charset(content_type: &str) -> Option<&str> {
    let lower = content_type.to_ascii_lowercase();
    lower.match_indices("charset=").find_map(|(at, mark)| {
        let rest = &content_type[at + mark.len()..];
        let end = rest.bytes().take_while(|b| is_word(*b) || *b == b'-').count();
        (end > 0).then(|| &rest[..end])
    })
}
