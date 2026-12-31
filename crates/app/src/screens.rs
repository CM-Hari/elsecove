//! The app's own pages, taken unchanged from the original app.
use engine::File;
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};

const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/screens.rs"));
pub const NAME: &str = env!("PRODUCT_NAME");

pub fn file(host: &str, path: &str) -> Option<File> {
    if (host, path) == ("ui", "brand.mjs") {
        let text = format!("export const NAME = {};", serde_json::Value::from(NAME));
        return Some(File { kind: "text/javascript", bytes: Cow::Owned(text.into_bytes()) });
    }
    let key = format!("{host}/{path}");
    FILES.iter().find(|f| f.0 == key).map(|&(_, kind, bytes)| {
        let words = matches!(kind, "text/html" | "text/javascript") && cfg!(not(target_os = "macos"));
        let changed = std::str::from_utf8(bytes).ok().filter(|_| words).map(signs).filter(|s| s.len() != bytes.len());
        File { kind, bytes: changed.map_or(Cow::Borrowed(bytes), |s| Cow::Owned(s.into_bytes())) }
    })
}

/// The page of the app's window as a new install gets it: black from its first moment, so that nothing is seen before the welcome.
pub fn at_night(page: File) -> File {
    let text = String::from_utf8_lossy(&page.bytes).replacen("<html ", "<html class=\"welcoming\" ", 1);
    File { kind: page.kind, bytes: Cow::Owned(text.into_bytes()) }
}

/// The signs on a Mac's keys. Elsewhere the keys have names, and another order.
pub fn signs(text: &str) -> String {
    if cfg!(target_os = "macos") { text.into() } else { named(text) }
}

/// `⇧⌘M` becomes `Ctrl+Shift+M`. A sign that stands alone is a key of its own and stays.
fn named(text: &str) -> String {
    static KEYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([⌃⌥⇧⌘]+)(\$\{|↩|[^\s'⌃⌥⇧⌘])").expect("a fixed pattern"));
    let name = |found: &regex::Captures| {
        let (signs, key) = (&found[1], &found[2]);
        if !signs.contains(['⌘', '⌃']) {
            return found[0].to_string();
        }
        // Ctrl with a number is a tab here, so the spaces are on Alt. The number stands in braces in the script.
        let space = signs == "⌃" && (key == "${" || key.starts_with(|c: char| c.is_ascii_digit()));
        let mut out = String::from(if space { "Alt+" } else { "Ctrl+" });
        out.push_str(if signs.contains('⌥') { "Alt+" } else { "" });
        out.push_str(if signs.contains('⇧') { "Shift+" } else { "" });
        out + if key == "↩" { "Enter" } else { key }
    };
    KEYS.replace_all(text, name).into_owned()
}

/// Runs in one of our pages before its own scripts.
pub fn script(host: &str) -> String {
    let sheets = FILES.iter().filter(|f| f.1 == "text/css" && f.0.split('/').next() == Some(host));
    let rules: Vec<(String, bool)> = sheets.flat_map(|f| drags(std::str::from_utf8(f.2).unwrap_or_default())).collect();
    include_str!("bridge.js").replacen("DRAGS", &serde_json::json!(rules).to_string(), 1)
}

/// Each selector of a style sheet that says whether the window can be moved there.
fn drags(css: &str) -> Vec<(String, bool)> {
    const KEY: &str = "-webkit-app-region:";
    let mut out = Vec::new();
    for (at, _) in css.match_indices(KEY) {
        let drags = css[at + KEY.len()..].trim_start().starts_with("drag");
        let Some(open) = css[..at].rfind('{') else { continue };
        let start = css[..open].rfind(['}', '{', '/']).map_or(0, |i| i + 1);
        let (mut depth, mut from) = (0, start);
        for (i, c) in css[start..open].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    out.push((css[from..start + i].trim().to_string(), drags));
                    from = start + i + 1;
                }
                _ => {}
            }
        }
        out.push((css[from..open].trim().to_string(), drags));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_where_the_window_can_be_moved() {
        let css = "/* note */ #a { x: 1; -webkit-app-region: drag; }\n.b :is(#a, #c), body:has(d[e]) #a { -webkit-app-region: no-drag; }";
        assert_eq!(drags(css), [("#a".into(), true), (".b :is(#a, #c)".into(), false), ("body:has(d[e]) #a".into(), false)]);
        let ours = drags(std::str::from_utf8(&file("ui", "style.css").unwrap().bytes).unwrap());
        assert!(ours.contains(&("#side".into(), true)) && ours.contains(&("#side button".into(), false)), "{ours:?}");
    }

    #[test]
    fn names_the_keys_of_other_computers() {
        for (mac, other) in [
            ("'⌘T'", "'Ctrl+T'"),
            ("'⇧⌘M'", "'Ctrl+Shift+M'"),
            ("Rotate  ⌥⌘R\"", "Rotate  Ctrl+Alt+R\""),
            ("'⌃`'", "'Ctrl+`'"),
            ("`  ⌃${i + 1}`", "`  Alt+${i + 1}`"),
            ("Send  ⌘↩", "Send  Ctrl+Enter"),
            ("Save  ⌘Return", "Save  Ctrl+Return"),
            ("key('⇧', `dim`)", "key('⇧', `dim`)"),
            ("mac ? '⌘' : 'Ctrl'", "mac ? '⌘' : 'Ctrl'"),
        ] {
            assert_eq!(named(mac), other);
        }
        let left =
            |f: &(&str, &str, &[u8])| f.1 == "text/javascript" && !f.0.contains("xterm") && named(std::str::from_utf8(f.2).unwrap()).contains(['⌃', '⌥']);
        assert!(!FILES.iter().any(left));
    }

    #[test]
    fn a_new_install_starts_in_the_dark() {
        let page = file("ui", "index.html").unwrap();
        let text = String::from_utf8(at_night(page).bytes.into_owned()).unwrap();
        assert!(text.contains("<html class=\"welcoming\" lang="));
        for (name, word) in [("welcome.css", "html.welcoming"), ("ui.js", "classList.remove('welcoming')")] {
            assert!(String::from_utf8_lossy(&file("ui", name).unwrap().bytes).contains(word), "{name}");
        }
    }

    #[test]
    fn has_every_page_and_nothing_else() {
        for (host, path) in [
            ("ui", "index.html"),
            ("ui", "tell.mjs"),
            ("term", "xterm.mjs"),
            ("device", "devices.mjs"),
            ("device", "glass.webp"),
            ("film", "film.js"),
            ("ui", "brand.mjs"),
        ] {
            assert!(file(host, path).is_some(), "{host}/{path}");
        }
        assert!(file("device", "guest.cjs").is_none() && file("ui", "../Cargo.toml").is_none());
    }
}
