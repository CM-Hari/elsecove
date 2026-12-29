//! The commands that run on a machine must stay what they were, letter by letter.
mod help;
use facts::{
    apps::list_apps,
    health::health,
    pulse::{self, facts, watch},
    traffic::connections,
};
use help::{Pretend, saved};
use std::path::{Path, PathBuf};

/// Every command, as it is really sent.
async fn commands() -> Vec<(&'static str, String)> {
    let machine = Pretend::says("==");
    let mut all = Vec::new();
    list_apps(&machine).await.unwrap();
    all.push(("apps", machine.asked()));
    health(&machine).await;
    all.push(("health", machine.asked()));
    connections(&machine).await.unwrap();
    all.push(("connections", machine.asked()));
    facts(&machine).await.unwrap();
    all.push(("facts", machine.asked()));
    watch(&machine, pulse::SERVER_EVERY, |_| {}).await.unwrap();
    all.push(("watch", machine.asked()));
    watch(&machine, 5, |_| {}).await.unwrap();
    all.push(("watch 5", machine.asked()));
    all
}

#[tokio::test]
async fn are_the_ones_the_original_sent() {
    let saved = saved("commands.json");
    for (name, command) in commands().await {
        let want = saved.iter().find(|r| r[0] == name).unwrap();
        assert_eq!(command, want[1].as_str().unwrap(), "{name}");
    }
}

/// The folder of the original: `REFERENCE`, or one next to this project.
fn reference() -> Option<PathBuf> {
    let known = |p: &Path| ["brand", "apps", "health", "pulse", "traffic"].iter().all(|f| p.join(format!("core/{f}.mjs")).is_file());
    if let Some(p) = std::env::var_os("REFERENCE") {
        return Some(p.into()).filter(|p: &PathBuf| known(p));
    }
    let around = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3)?;
    std::fs::read_dir(around).ok()?.flatten().map(|e| e.path()).find(|p| known(p))
}

/// Takes one text out of the original's source, and undoes how it is written there.
fn written(source: &str, start: &str) -> String {
    let at = source.find(start).unwrap_or_else(|| panic!("{start} is not there any more")) + start.len();
    let (mark, mut chars, mut out) = (source[at..].chars().next().unwrap(), source[at..].chars().skip(1), String::new());
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next().unwrap() {
                c @ ('\\' | '$' | '`' | '\'' | '/') => out.push(c),
                c => panic!("\\{c} is new"),
            },
            c if c == mark => break,
            c => out.push(c),
        }
    }
    out
}

#[tokio::test]
async fn are_still_the_same_in_the_original() {
    let Some(from) = reference() else { return println!("skipped: the original is not here") };
    let read = |f: &str| std::fs::read_to_string(from.join("core").join(f)).unwrap();
    let (apps, pulse) = (read("apps.mjs"), read("pulse.mjs"));
    let plain = |script: String| format!("sh -c '{}'", script.replace('\'', r"'\''"));
    let quoted = |script: String| format!("sh -c '{}'", script.replace('\\', "\0").replace('\'', r#"'"'"'"#).replace('\0', r#"'"\\"'"#));
    let looping = written(&pulse, "const LOOP = every => ").replace("${PICK}", &written(&pulse, "const PICK = "));
    let want = [
        (
            "apps",
            plain(
                written(&apps, "const SCRIPT = ").replace("${LINUX}", &written(&apps, "const LINUX = ")).replace("${OTHER}", &written(&apps, "const OTHER = ")),
            ),
        ),
        ("health", plain(written(&read("health.mjs"), "const SCRIPT = "))),
        ("connections", format!("sh -c '{}'", written(&read("traffic.mjs"), "const SCRIPT = "))),
        ("facts", quoted(written(&pulse, "const FACTS = "))),
        ("watch", quoted(looping.replace("${every}", "2"))),
        ("watch 5", quoted(looping.replace("${every}", "5"))),
    ];
    let sent = commands().await;
    assert_eq!(sent.len(), want.len());
    for ((name, sent), (same, want)) in sent.into_iter().zip(want) {
        assert_eq!((name, sent), (same, want));
    }
}
