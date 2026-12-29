//! The phones and tablets of the device view, and how much of their screen each browser keeps for itself. Data and sums only, so that the app,
//! the drawing and the tests agree. To add a device, write a row in `devices/list.rs`. Where each number comes from is in `devices/sources.md`.
mod agent;
mod layout;
mod list;

pub use agent::{Agent, Brand, Hints, VERSIONS, Versions, agent};
pub use layout::{Bar, Layout, Rect, Sides, Span, View, arrange};

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Ios,
    Ipados,
    Android,
}

/// An open foldable counts as a tablet, because browsers lay out by the width they get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Phone,
    Tablet,
}

/// Which screen of the iPhone Duo this is. Safari has a layout of its own for it, which no other iPhone has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Duo {
    Outer,
    Inner,
}

/// How round the corners are: all the same, or one by one from the upper left, clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Corner {
    All(f64),
    Each([f64; 4]),
}

/// What the screen leaves out for the camera. In CSS pixels, except for `Eye`, which sits in the border and says how far down that edge it is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Cut {
    Island {
        w: f64,
        h: f64,
        y: f64,
    },
    Notch {
        w: f64,
        h: f64,
    },
    /// Without `x` it is in the middle.
    Hole {
        w: f64,
        h: f64,
        y: f64,
        x: Option<f64>,
    },
    Drop {
        w: f64,
        h: f64,
    },
    /// Across, down and radius of each.
    Lenses {
        at: Vec<[f64; 3]>,
    },
    Eye {
        edge: String,
        at: f64,
    },
    /// No camera in the screen, but a round button under it.
    Home,
}

/// A button: which edge (`l`, `r`, `t` or `b`), how far its middle is from the top or the left, how long it is, both in millimetres, and what it does.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Button(pub String, pub f64, pub f64, pub String);

/// One device. Sizes are in CSS pixels, the way it is held upright. Written as JSON it is exactly what the drawing in the phone window expects.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// `closed` or `open`, for a phone that folds and is in the list twice.
    pub note: Option<String>,
    pub os: Os,
    pub kind: Kind,
    pub duo: Option<Duo>,
    pub w: f64,
    pub h: f64,
    /// Real pixels to a CSS pixel.
    pub dpr: f64,
    /// The body, in millimetres.
    pub mm: [f64; 2],
    /// CSS pixels to a millimetre.
    pub per: f64,
    /// How wide the metal is, in millimetres.
    pub rim: f64,
    pub corner: Corner,
    /// How round the body is, where that does not follow from the screen.
    pub round: Option<Corner>,
    /// The status bar, and the strip at the bottom that belongs to the system.
    pub top: f64,
    pub low: f64,
    /// How much wider the border is at the bottom than in the middle, and at the left, in millimetres.
    #[serde(default)]
    pub chin: f64,
    #[serde(default)]
    pub lean: f64,
    pub hinge: Option<f64>,
    pub crease: Option<String>,
    pub cut: Option<Cut>,
    pub keys: Vec<Button>,
    /// Its colours, by their names in `metal`. The first one is shown at the start.
    pub metals: Vec<String>,
    /// What Chrome says when a site asks for the model, and the version of Android.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub v: String,
    /// Big enough and with enough memory that Chrome asks for desktop sites.
    #[serde(default)]
    pub roomy: bool,
    #[serde(default)]
    pub fold: bool,
    #[serde(default)]
    pub flip: bool,
    /// The page's width is an estimate. Check it on a real one before you rely on it.
    #[serde(default)]
    pub est: bool,
    #[serde(skip)]
    json: Value,
}

impl Serialize for Device {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.json.serialize(s)
    }
}

/// A heading in the list of devices and what stands under it. In JSON: `["iPhone", [...]]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group(pub &'static str, pub Vec<&'static Device>);

static ALL: LazyLock<Vec<(&'static str, Device)>> = LazyLock::new(list::read);
static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    let mut groups: Vec<Group> = Vec::new();
    for (name, device) in ALL.iter() {
        match groups.iter_mut().find(|g| g.0 == *name) {
            Some(group) => group.1.push(device),
            None => groups.push(Group(name, vec![device])),
        }
    }
    groups
});

pub fn groups() -> &'static [Group] {
    &GROUPS
}

pub fn devices() -> impl Iterator<Item = &'static Device> {
    ALL.iter().map(|(_, d)| d)
}

/// The device a new phone window starts with: the first of the list.
pub fn first() -> &'static Device {
    &ALL[0].1
}

pub fn find(id: &str) -> Option<&'static Device> {
    devices().find(|d| d.id == id)
}

/// The device with this name, or the first one if there is none.
pub fn device(id: &str) -> &'static Device {
    find(id).unwrap_or_else(first)
}

/// The edge of the body: what the colour is called, the colour itself, its highlight and its dark line.
pub fn metal(id: &str) -> Option<&'static [&'static str; 4]> {
    list::METALS.iter().find(|m| m.0 == id).map(|m| &m.1)
}

/// The same phone folded the other way, if it folds.
pub fn folded(d: &Device) -> Option<&'static Device> {
    d.note.as_ref()?;
    devices().find(|x| x.name == d.name && x.id != d.id)
}

/// Opening an iPhone Duo leaves you holding it on its side; the Android ones stay upright.
pub fn tips(d: &Device) -> bool {
    d.duo.is_some()
}

/// How thick the black and metal around the screen is, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Edges {
    #[serde(serialize_with = "crate::js::write")]
    pub l: f64,
    #[serde(serialize_with = "crate::js::write")]
    pub r: f64,
    #[serde(serialize_with = "crate::js::write")]
    pub t: f64,
    #[serde(serialize_with = "crate::js::write")]
    pub b: f64,
}

pub fn edges(d: &Device) -> Edges {
    let (x, y) = ((d.mm[0] * d.per - d.w) / 2.0, (d.mm[1] * d.per - d.h) / 2.0);
    let (chin, lean) = (d.chin * d.per, d.lean * d.per);
    Edges { l: x + lean, r: x - lean, t: y - chin, b: y + chin }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Browser {
    Safari,
    Chrome,
    Brave,
}

pub const BROWSERS: [Browser; 3] = [Browser::Safari, Browser::Chrome, Browser::Brave];

impl Browser {
    /// As the settings, the screens and the AI tools write it.
    pub fn id(self) -> &'static str {
        match self {
            Browser::Safari => "safari",
            Browser::Chrome => "chrome",
            Browser::Brave => "brave",
        }
    }

    /// As people read it.
    pub fn name(self) -> &'static str {
        match self {
            Browser::Safari => "Safari",
            Browser::Chrome => "Chrome",
            Browser::Brave => "Brave",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        BROWSERS.into_iter().find(|b| b.id() == id)
    }
}

impl Serialize for Browser {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

/// The browsers that exist for a device.
pub fn offers(d: &Device) -> &'static [Browser] {
    if d.os == Os::Android { &BROWSERS[1..] } else { &BROWSERS }
}

/// The browser that was asked for if the device has it, and Chrome if not.
pub fn suited(d: &Device, browser: &str) -> Browser {
    Browser::from_id(browser).filter(|b| offers(d).contains(b)).unwrap_or(Browser::Chrome)
}
