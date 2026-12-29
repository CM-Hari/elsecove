//! The product's name is written in one place, the workspace's Cargo.toml. Functions here that need it take it as an argument.
use std::{fs, path::Path};

fn files(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push((path.display().to_string(), fs::read_to_string(&path).unwrap_or_default().to_lowercase()));
        }
    }
}

#[test]
fn the_name_is_nowhere_in_here() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let settings = fs::read_to_string(here.join("../../Cargo.toml")).unwrap();
    let product = settings.split("[workspace.metadata.product]").nth(1).unwrap().split("\n[").next().unwrap();
    let names: Vec<String> = product.lines().filter_map(|l| l.split('"').nth(1)).map(str::to_lowercase).collect();
    assert!(names.len() >= 2 && names.iter().all(|n| n.len() > 2), "{names:?}");
    let mut found = Vec::new();
    files(here, &mut found);
    assert!(found.len() > 40, "only {} files", found.len());
    let named: Vec<&str> = found.iter().filter(|(_, text)| names.iter().any(|n| text.contains(n))).map(|(path, _)| path.as_str()).collect();
    assert!(named.is_empty(), "{named:?}");
}
