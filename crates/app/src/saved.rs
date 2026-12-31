//! What is remembered between two starts, in the same form as the original app keeps it.
use crate::private;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

/// The space on this computer that is always there.
pub const HERE: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
/// The same in the middle of a sentence.
pub const THIS: &str = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
/// What draws the pages, and changes with an update.
pub const SYSTEM: &str = if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(windows) {
    "WebView2"
} else {
    "WebKit"
};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Fav {
    pub url: String,
    pub title: String,
    pub icon: String,
}

/// A tab as it is kept: a page that sleeps until you open it.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Kept {
    /// The port of this address had been allowed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ok: bool,
    pub url: String,
    pub title: String,
    pub icon: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Dock {
    pub open: bool,
    pub side: String,
    pub tall: f64,
    pub wide: f64,
    pub pane: String,
}

impl Default for Dock {
    fn default() -> Self {
        Self { open: false, side: "bottom".into(), tall: 330., wide: 480., pane: "dev".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Space {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hue: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<Kept>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<Kept>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Saved {
    pub servers: Map<String, Value>,
    pub spaces: indexmap::IndexMap<String, Space>,
    pub exit: String,
    pub engine: String,
    pub suggest: bool,
    pub side: bool,
    pub width: f64,
    pub dock: Dock,
    pub order: Vec<String>,
    pub favs: Vec<Fav>,
    /// Makes the names of the profiles on disk different for every install.
    pub seed: String,
    /// The welcome has not been finished or skipped yet. Only a new install starts with it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub welcome: bool,
    /// Kept as it is: written by a part that is not here yet, or by a newer version.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            servers: Map::new(),
            spaces: Default::default(),
            exit: String::new(),
            engine: "google".into(),
            suggest: true,
            side: true,
            width: 248.,
            dock: Dock::default(),
            order: Vec::new(),
            favs: serde_json::from_str(include_str!("favourites.json")).unwrap_or_default(),
            seed: String::new(),
            welcome: false,
            rest: Map::new(),
        }
    }
}

pub struct Store {
    file: PathBuf,
    pub now: Saved,
}

impl Store {
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("state.json");
        let mut now = match fs::read(&file) {
            Err(e) => Saved { welcome: e.kind() == ErrorKind::NotFound, ..Saved::default() },
            Ok(bytes) => read(&bytes).unwrap_or_else(|| {
                // Never write over something that could not be read: it may be worth saving by hand.
                let _ = fs::rename(&file, folder.join("state.unreadable.json"));
                Saved::default()
            }),
        };
        if now.order.is_empty() {
            let last = |n: &str| now.servers.get(n).and_then(|s| s["last"].as_f64()).unwrap_or(0.);
            let mut names: Vec<String> = now.servers.keys().cloned().collect();
            names.sort_by(|a, b| last(b).total_cmp(&last(a)));
            now.order = std::iter::once(HERE.to_string()).chain(names).collect();
        }
        if now.seed.is_empty() {
            now.seed = private::word();
        }
        Self { file, now }
    }

    pub fn save(&self) {
        if let Err(e) = self.write() {
            eprintln!("The settings could not be saved: {e}");
        }
    }

    fn write(&self) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            private::make(folder)?;
        }
        let new = self.file.with_extension("json.new");
        let mut out = Vec::new();
        let format = serde_json::ser::PrettyFormatter::with_indent(b" ");
        self.now.serialize(&mut serde_json::Serializer::with_formatter(&mut out, format))?;
        let _ = fs::remove_file(&new);
        private::create(&new)?.write_all(&out)?;
        fs::rename(&new, &self.file)
    }
}

/// A stored `null` counts as missing.
fn read(bytes: &[u8]) -> Option<Saved> {
    let mut all: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
    all.retain(|_, v| !v.is_null());
    serde_json::from_value(Value::Object(all)).ok()
}

/// The same name always gives the same profile on this install (FNV-1a, 128 bits).
pub fn profile_id(seed: &str, name: &str) -> [u8; 16] {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in seed.bytes().chain([0]).chain(name.bytes()) {
        h = (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    h.to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_install_is_welcomed() {
        let folder = std::env::temp_dir().join(format!("welcome-{}", private::word()));
        let mut store = Store::open(&folder);
        assert!(store.now.welcome);
        store.save();
        assert!(Store::open(&folder).now.welcome, "ended in the middle of it, so it comes again");
        store.now.welcome = false;
        store.save();
        assert!(!Store::open(&folder).now.welcome);
        fs::write(folder.join("state.json"), r#"{"seed":"a"}"#).unwrap();
        assert!(!Store::open(&folder).now.welcome, "an update of a version that did not have it");
        fs::remove_dir_all(&folder).unwrap();
    }
}
