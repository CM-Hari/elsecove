//! Rules that WebKit itself keeps, on every system the same: which page may call what.
/// This Mac under any of its names, and where clouds hand out logins. WebKit writes every address in its usual form before it compares, and knows no "or".
const HERE: [&str; 10] = [
    r"localhost\\.?",
    r"[^/:]*\\.localhost\\.?",
    r"127\\.[0-9.]+",
    r"0\\.0\\.0\\.0",
    r"168\\.63\\.129\\.16",
    r"192\\.0\\.0\\.192",
    r"169\\.254\\.[0-9.]+",
    r"\\[::1\\]",
    r"\\[::\\]",
    r"\\[::ffff:[0-9a-f:]+\\]",
];
/// The network around it.
const AROUND: [&str; 11] = [
    r"10\\.[0-9]+\\.[0-9.]+",
    r"192\\.168\\.[0-9.]+",
    r"172\\.1[6-9]\\.[0-9.]+",
    r"172\\.2[0-9]\\.[0-9.]+",
    r"172\\.3[01]\\.[0-9.]+",
    r"100\\.6[4-9]\\.[0-9.]+",
    r"100\\.[7-9][0-9]\\.[0-9.]+",
    r"100\\.1[01][0-9]\\.[0-9.]+",
    r"100\\.12[0-7]\\.[0-9.]+",
    r"\\[f[cd][0-9a-f][0-9a-f]:[0-9a-f:]+\\]",
    r"\\[fe[89ab][0-9a-f]:[0-9a-f:]+\\]",
];
/// Everything a page asks for except pages: where tabs and frames go is asked about elsewhere.
const PARTS: &str = r#"["image","style-sheet","script","font","raw","svg-document","media","ping","fetch","websocket","other"]"#;

/// For pages of your own spaces. `direct`: these pages do not go through the proxy, so the rules are all there is, for http too. `frames`: compare with the frame that asks, not with the whole page.
pub fn own(direct: bool, frames: bool) -> Vec<String> {
    let key = if frames { "unless-frame-url" } else { "unless-top-url" };
    let from = |hosts: &[&str]| hosts.iter().map(|h| format!(r#""^https?://{h}[:/]""#)).collect::<Vec<_>>().join(",");
    let (here, both) = (from(&HERE), from(&[&HERE[..], &AROUND[..]].concat()));
    let schemes: &[&str] = if direct { &["https?", "wss?"] } else { &["https", "wss?"] };
    let rule = |hosts: &[&'static str], pages: &str| -> Vec<String> {
        let line = |s: &str, h: &str| {
            format!(r#"{{"trigger":{{"url-filter":"^{s}://{h}[:/]","resource-type":{PARTS},"{key}":[{pages}]}},"action":{{"type":"block"}}}}"#)
        };
        hosts.iter().flat_map(|h| schemes.iter().map(move |s| line(s, h))).collect()
    };
    [rule(&HERE, &here), rule(&AROUND, &both)].concat()
}

/// For pages of a server: what WebKit would send around the proxy, https and WebSockets to this computer.
pub fn fence() -> Vec<String> {
    let hosts = [r"localhost\\.?", r"127\\.[0-9.]+", r"0\\.0\\.0\\.0", r"\\[::1\\]", r"\\[::\\]", r"\\[::ffff:[0-9a-f:]+\\]"];
    ["https", "wss", "ws"]
        .iter()
        .flat_map(|scheme| hosts.iter().map(move |host| format!(r#"{{"trigger":{{"url-filter":"^{scheme}://{host}[:/]"}},"action":{{"type":"block"}}}}"#)))
        .collect()
}

/// Frames in a page go no closer to home than the page is. A Mac says which frame wants to go where, so there the app decides that itself.
#[cfg(target_os = "linux")]
pub fn frames() -> Vec<String> {
    let from = |hosts: &[&str]| hosts.iter().map(|h| format!(r#""^https?://{h}[:/]""#)).collect::<Vec<_>>().join(",");
    let (here, both) = (from(&HERE), from(&[&HERE[..], &AROUND[..]].concat()));
    let rule = |hosts: &[&str], pages: &str| -> Vec<String> {
        let line = |h: &&str, key: &str, also: &str| {
            format!(
                r#"{{"trigger":{{"url-filter":"^https?://{h}[:/]","resource-type":["document"],"load-context":["child-frame"],"{key}":[{pages}{also}]}},"action":{{"type":"block"}}}}"#
            )
        };
        // A new frame is empty at first, so then only the whole page counts.
        hosts.iter().flat_map(|h| [line(h, "unless-top-url", ""), line(h, "unless-frame-url", r#","^about:""#)]).collect()
    };
    [rule(&HERE, &here), rule(&AROUND, &both)].concat()
}
