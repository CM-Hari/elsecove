//! Every device, one row each. To add one, copy the row of a phone like it and change the numbers; `./dev test -p tools` says what is missing.
//!
//! A row holds what is special about a device. What a family shares is filled in by `ios`, `pad`, `droid` and `tab` below, and a row may say otherwise.
//! `w`, `h`, `corner`, `top` and `cut` are in CSS pixels, held upright. `mm` is the body, `keys` the buttons; both are the makers' own millimetres.
//! `est` marks a device whose page width is an estimate. What each name means is at `Device`, where the numbers come from is in sources.md.
use super::Device;
use crate::js::{number, spread};
use serde_json::{Value, json};

/// The edge of the body: main colour, highlight, dark line. Sampled by eye, so close and not exact.
pub(super) const METALS: &[(&str, [&str; 4])] = &[
    ("black", ["Black", "#211f21", "#726f72", "#141314"]),
    ("silver", ["Silver", "#bdbdbd", "#f4f4f4", "#808080"]),
    ("glacier", ["Glacier", "#b1bed1", "#e9f1fc", "#818ea2"]),
    ("burgundy", ["Burgundy", "#4b2c31", "#a17078", "#381f23"]),
    ("star", ["Star White", "#d0cec7", "#f1efe9", "#514e47"]),
    ("night", ["Night Sky", "#4d5b74", "#8ba3c6", "#1f2635"]),
    ("cloud", ["Cloud White", "#d8d7d7", "#ffffff", "#6c6b6b"]),
    ("space", ["Space Black", "#1a1a1e", "#8d8d90", "#050506"]),
    ("gold", ["Light Gold", "#dcd0b7", "#fffff9", "#8d8168"]),
    ("sky", ["Sky Blue", "#c6d4df", "#f7ffff", "#6d7c86"]),
    ("orange", ["Cosmic Orange", "#ee834d", "#fed0a6", "#c4562a"]),
    ("deep", ["Deep Blue", "#434a5d", "#8e95ac", "#292e3c"]),
    ("white", ["White", "#cdcccb", "#ededed", "#727170"]),
    ("graphite", ["Black", "#2b2b2b", "#5a5a5a", "#1a1a1a"]),
    ("pink", ["Soft Pink", "#e4cccf", "#f1dfe2", "#b0979a"]),
    ("gray", ["Space Gray", "#747275", "#9a999b", "#5d5b5e"]),
    ("blue", ["Blue", "#aac2c4", "#ccddde", "#83999a"]),
    ("purple", ["Purple", "#cfc7d4", "#e4dde5", "#a89fae"]),
    ("starlight", ["Starlight", "#d0c9be", "#e4ded7", "#a69e92"]),
    ("midnight", ["Midnight", "#31363a", "#9da2a6", "#1e2022"]),
    ("frost", ["Frost", "#babbd0", "#e3e4f2", "#83849a"]),
    ("pistachio", ["Pistachio", "#aba978", "#d3d1a4", "#74724a"]),
    ("hibiscus", ["Hibiscus", "#d2186d", "#f277ab", "#8d0c47"]),
    ("obsidian", ["Obsidian", "#2b2b2b", "#6a6a6c", "#161616"]),
    ("canyon", ["Canyon", "#bf695d", "#f6a593", "#81413a"]),
    ("olive", ["Olive", "#8c9178", "#bbc0a6", "#5b5f4b"]),
    ("fog", ["Fog", "#d1dad6", "#f1f7f5", "#97a19d"]),
    ("berry", ["Berry", "#f34656", "#ff98a1", "#a92733"]),
    ("lavender", ["Lavender", "#c9d1f8", "#eef1ff", "#8f98c4"]),
    ("violet", ["Cobalt Violet", "#5b5a7c", "#9b9abf", "#38374f"]),
    ("navy", ["Navy", "#2d3446", "#6c7690", "#1a1f2c"]),
    ("cream", ["Cream", "#dcd6c8", "#f7f3ea", "#9f998b"]),
    ("yellow", ["Yellow", "#ddcc63", "#fef095", "#b89a24"]),
    ("rose", ["Pink", "#fb8697", "#ffc2cc", "#d9465a"]),
];

// ---- buttons ----
// Which edge, how far their middle is from the top (or from the left, on the top and bottom edge), how long they are, all in mm, and what they do.
// A rocker is one piece of metal for both volumes, louder at the top.
type Key = (&'static str, f64, f64, &'static str);
const PRO: [Key; 5] = [("l", 34.3, 6.9, "action"), ("l", 48.4, 11.2, "up"), ("l", 62.6, 11.2, "down"), ("r", 55.5, 17.7, "power"), ("r", 98.4, 17.1, "camera")];
const E: [Key; 4] = [("l", 31.1, 6.9, "action"), ("l", 45.2, 11.2, "up"), ("l", 59.4, 11.2, "down"), ("r", 52.3, 17.6, "power")];
const MUTE: [Key; 4] = [("l", 32.1, 5.5, "silent"), ("l", 45.5, 11.1, "up"), ("l", 59.6, 11.1, "down"), ("r", 52.5, 17.7, "power")];
/// Where the ones on Android phones sit is judged from photos.
const SAMSUNG: [Key; 2] = [("r", 41.0, 20.0, "rocker"), ("r", 63.5, 10.5, "power")];

/// The same buttons, all a bit lower or higher.
fn moved<const N: usize>(keys: [Key; N], by: f64) -> [Key; N] {
    keys.map(|(edge, at, len, role)| (edge, at + by, len, role))
}
/// The iPhones that are not a Pro have the same buttons, slightly higher.
fn plain() -> [Key; 5] {
    moved(PRO, -0.2)
}
fn pad_keys(x: f64, len: f64, up: f64, down: f64) -> [Key; 3] {
    [("t", x, len, "power"), ("r", up, 10.0, "up"), ("r", down, 10.0, "down")]
}
fn right(power: f64, volume: f64) -> [Key; 2] {
    [("r", power, 11.0, "power"), ("r", volume, 21.0, "rocker")]
}

// ---- cameras ----
fn island(w: f64, y: f64) -> Value {
    json!({ "kind": "island", "w": w, "h": 36.7, "y": y })
}
fn notch(w: f64, h: f64) -> Value {
    json!({ "kind": "notch", "w": w, "h": h })
}
/// How wide the hole is and how far down its middle. It sits in the middle of the screen.
fn hole(d: f64, y: f64) -> Value {
    json!({ "kind": "hole", "w": d, "h": d, "y": y - d / 2.0 })
}
/// The same, somewhere else on the screen.
fn hole_at(d: f64, y: f64, x: f64) -> Value {
    json!({ "kind": "hole", "w": d, "h": d, "y": y - d / 2.0, "x": x })
}
fn drop() -> Value {
    json!({ "kind": "drop", "w": 30, "h": 27 })
}
/// In the border of a tablet, so the screen itself has nothing cut out.
fn eye() -> Value {
    json!({ "kind": "eye", "edge": "r", "at": 0.48 })
}

// ---- families ----
/// Apple's devices. `per`, CSS pixels to a millimetre, stands last, whether the row or its family sets it.
fn apple(family: Value, per: f64, row: Value) -> Value {
    let mut all = spread(family, row);
    let own = all.shift_remove("per");
    all.insert("per".into(), own.unwrap_or(per.into()));
    Value::Object(all)
}
fn ios(row: Value) -> Value {
    apple(json!({ "os": "ios", "kind": "phone", "dpr": 3, "rim": 1.2, "low": 34 }), 6.0367, row)
}
fn pad(row: Value) -> Value {
    apple(json!({ "os": "ipados", "kind": "tablet", "dpr": 2, "rim": 0.9, "top": 24, "low": 20, "cut": eye() }), 5.1975, row)
}
/// Android. `side` is how wide the border is at the left and right, in millimetres; it says how many CSS pixels a millimetre has.
fn droid(row: Value) -> Value {
    let read = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    let per = read(&row["w"]) / (read(&row["mm"][0]) - 2.0 * read(&row["side"]));
    let mut all = spread(json!({ "os": "android", "kind": "phone", "rim": 1.3, "low": 24, "v": "17.0.0", "keys": SAMSUNG, "per": per }), row);
    all.shift_remove("side");
    Value::Object(all)
}
/// An Android tablet, or a foldable that is open: browsers lay out by the width they get.
fn tab(row: Value) -> Value {
    let keys: [Key; 2] = [("r", 38.0, 12.0, "power"), ("r", 62.0, 22.0, "rocker")];
    droid(Value::Object(spread(json!({ "kind": "tablet", "top": 24, "cut": eye(), "keys": keys }), row)))
}

// ---- the rows ----
fn iphones() -> Vec<Value> {
    [
        json!({ "id": "iphone-18-pro", "name": "iPhone 18 Pro", "w": 402, "h": 874, "mm": [71.9, 150], "corner": 62, "top": 62, "cut": island(94.7, 14.0), "keys": PRO, "metals": ["silver", "black", "glacier", "burgundy"] }),
        json!({ "id": "iphone-18-pro-max", "name": "iPhone 18 Pro Max", "w": 440, "h": 956, "mm": [78, 163.4], "corner": 62, "top": 62, "cut": island(94.7, 14.0), "keys": PRO, "metals": ["silver", "black", "glacier", "burgundy"] }),
        // Folded shut, the hinge is on the left: a wider border there, and almost square corners. Opened, it is wider than tall, so unfolding also turns it.
        // `duo` marks Safari's own layout for it, which no other iPhone has.
        json!({ "id": "iphone-duo", "name": "iPhone Duo", "note": "closed", "duo": "outer", "w": 466, "h": 678, "mm": [84.1, 117.8], "lean": 0.71, "corner": [8, 59, 59, 8], "round": [17, 75, 75, 17], "top": 0, "cut": { "kind": "hole", "w": 36.7, "h": 36.7, "y": 29.5, "x": 418.2 }, "keys": [["t", 57.7, 10.9, "up"], ["t", 44.4, 10.9, "down"], ["r", 42.9, 18.7, "power"], ["r", 85, 17.1, "camera"]], "metals": ["night", "star"], "est": true }),
        json!({ "id": "iphone-duo-open", "name": "iPhone Duo", "note": "open", "duo": "inner", "kind": "tablet", "w": 669, "h": 951, "mm": [117.8, 164.6], "rim": 0.9, "corner": 55, "round": 75, "top": 31, "crease": "across", "keys": [["r", 138.2, 10.9, "up"], ["r", 124.9, 10.9, "down"], ["b", 74.9, 18.7, "power"], ["b", 32.8, 17.1, "camera"]], "metals": ["night", "star"], "est": true }),
        json!({ "id": "iphone-air", "name": "iPhone Air", "w": 420, "h": 912, "mm": [74.7, 156.2], "corner": 62, "top": 68, "cut": island(125.2, 20.0), "keys": plain(), "metals": ["cloud", "space", "gold", "sky"] }),
        json!({ "id": "iphone-17-pro", "name": "iPhone 17 Pro", "w": 402, "h": 874, "mm": [71.9, 150], "corner": 62, "top": 62, "cut": island(125.2, 14.0), "keys": PRO, "metals": ["orange", "deep", "silver"] }),
        json!({ "id": "iphone-17", "name": "iPhone 17", "w": 402, "h": 874, "mm": [71.5, 149.6], "corner": 62, "top": 62, "cut": island(125.2, 14.0), "keys": plain(), "metals": ["white", "graphite"] }),
        json!({ "id": "iphone-17e", "name": "iPhone 17e", "w": 390, "h": 844, "mm": [71.5, 146.7], "corner": 47.33, "top": 47, "cut": notch(162.0, 34.0), "keys": E, "metals": ["graphite", "white", "pink"] }),
        json!({ "id": "iphone-16", "name": "iPhone 16", "w": 393, "h": 852, "mm": [71.6, 147.6], "corner": 55, "top": 59, "cut": island(125.0, 11.0), "keys": plain(), "metals": ["graphite", "white", "rose"] }),
        json!({ "id": "iphone-15", "name": "iPhone 15", "w": 393, "h": 852, "mm": [71.6, 147.6], "corner": 55, "top": 59, "cut": island(125.0, 11.0), "keys": MUTE, "metals": ["graphite", "pink", "blue"] }),
        json!({ "id": "iphone-14", "name": "iPhone 14", "w": 390, "h": 844, "mm": [71.5, 146.7], "corner": 47.33, "top": 47, "cut": notch(162.0, 34.0), "keys": MUTE, "metals": ["midnight", "starlight"] }),
        json!({ "id": "iphone-13-mini", "name": "iPhone 13 mini", "w": 375, "h": 812, "mm": [64.2, 131.5], "corner": 44, "top": 50, "cut": notch(174.0, 38.0), "keys": moved(MUTE, -3.0), "metals": ["midnight", "starlight"], "per": 6.506 }),
        json!({ "id": "iphone-se", "name": "iPhone SE", "w": 375, "h": 667, "dpr": 2, "mm": [67.3, 138.4], "corner": 0, "round": 64, "top": 20, "low": 0, "cut": { "kind": "home" }, "keys": [["l", 20.2, 5.5, "silent"], ["l", 34.1, 10.1, "up"], ["l", 46.6, 10.1, "down"], ["r", 34.1, 10.1, "power"]], "metals": ["midnight", "starlight"], "per": 6.418 }),
    ]
    .map(ios)
    .into()
}

fn ipads() -> Vec<Value> {
    [
        json!({ "id": "ipad-pro-13", "name": "iPad Pro 13-inch", "w": 1032, "h": 1376, "mm": [215.5, 281.6], "corner": 30, "keys": pad_keys(195.5, 12.0, 24.1, 36.0), "metals": ["space", "silver"] }),
        json!({ "id": "ipad-pro-11", "name": "iPad Pro 11-inch", "w": 834, "h": 1210, "mm": [177.5, 249.7], "corner": 30, "keys": pad_keys(157.5, 12.0, 24.1, 36.0), "metals": ["space", "silver"] }),
        json!({ "id": "ipad-air-13", "name": "iPad Air 13-inch", "w": 1024, "h": 1366, "mm": [214.9, 280.6], "corner": 18, "keys": pad_keys(193.7, 17.2, 24.5, 36.6), "metals": ["gray", "blue", "purple", "starlight"] }),
        json!({ "id": "ipad-air-11", "name": "iPad Air 11-inch", "w": 820, "h": 1180, "mm": [178.5, 247.6], "corner": 18, "keys": pad_keys(157.3, 17.2, 24.5, 36.6), "metals": ["blue", "gray", "purple", "starlight"] }),
        json!({ "id": "ipad", "name": "iPad", "w": 820, "h": 1180, "mm": [179.5, 248.6], "corner": 25, "keys": pad_keys(155.7, 17.1, 28.0, 40.0), "metals": ["silver", "blue", "rose", "yellow"] }),
        json!({ "id": "ipad-mini", "name": "iPad mini", "w": 756, "h": 1158, "mm": [132.6, 195.3], "corner": 47, "keys": [["t", 108.8, 18.5, "power"], ["t", 31.5, 10, "up"], ["t", 19.5, 10, "down"]], "metals": ["midnight", "starlight"], "per": 6.418 }),
    ]
    .map(pad)
    .into()
}

fn google() -> Vec<Value> {
    vec![
        droid(
            json!({ "id": "pixel-11", "name": "Pixel 11", "model": "Pixel 11", "w": 412, "h": 924, "dpr": 2.625, "mm": [72, 152.8], "side": 3.5, "corner": 52.6, "top": 66, "cut": hole(32.0, 32.8), "keys": right(47.0, 69.0), "metals": ["frost", "obsidian", "hibiscus", "pistachio"] }),
        ),
        droid(
            json!({ "id": "pixel-11-pro", "name": "Pixel 11 Pro", "model": "Pixel 11 Pro", "w": 427, "h": 952, "dpr": 3, "mm": [71.9, 152.7], "side": 3.1, "corner": 52.3, "top": 68, "cut": hole(32.7, 34.0), "keys": right(47.0, 69.0), "metals": ["fog", "obsidian", "canyon", "olive"] }),
        ),
        droid(
            json!({ "id": "pixel-11-pro-xl", "name": "Pixel 11 Pro XL", "model": "Pixel 11 Pro XL", "w": 448, "h": 998, "dpr": 3, "mm": [76.5, 162.7], "side": 3.1, "corner": 51, "top": 67, "cut": hole(32.0, 33.4), "keys": right(50.0, 73.0), "metals": ["fog", "obsidian", "canyon", "olive"] }),
        ),
        droid(
            json!({ "id": "pixel-10a", "name": "Pixel 10a", "model": "Pixel 10a", "w": 412, "h": 924, "dpr": 2.625, "mm": [73, 153.9], "side": 4, "corner": 43.8, "top": 58, "cut": hole(31.6, 32.8), "keys": right(47.0, 69.0), "metals": ["obsidian", "lavender", "berry", "fog"] }),
        ),
        droid(
            json!({ "id": "pixel-11-pro-fold", "name": "Pixel 11 Pro Fold", "note": "closed", "model": "Pixel 11 Pro Fold", "w": 444, "h": 961, "dpr": 2.4375, "mm": [76, 155.2], "side": 3.6, "corner": 47.2, "top": 65, "cut": hole(30.8, 32.6), "keys": right(56.0, 78.0), "metals": ["obsidian", "olive"], "est": true }),
        ),
        tab(
            json!({ "id": "pixel-11-pro-fold-open", "name": "Pixel 11 Pro Fold", "note": "open", "model": "Pixel 11 Pro Fold", "w": 852, "h": 883, "dpr": 2.4375, "mm": [150.4, 155.2], "side": 4.3, "corner": 34.9, "top": 65, "cut": hole_at(32.4, 32.8, 815.4), "keys": right(56.0, 78.0), "fold": true, "metals": ["obsidian", "olive"], "est": true }),
        ),
    ]
}

fn galaxy() -> Vec<Value> {
    vec![
        droid(
            json!({ "id": "galaxy-s26", "name": "Galaxy S26", "model": "SM-S942B", "v": "16.0.0", "w": 360, "h": 780, "dpr": 3, "mm": [71.7, 149.6], "side": 2.5, "corner": 30, "top": 34, "cut": hole(19.0, 19.0), "metals": ["black", "violet", "sky", "white"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-s26-ultra", "name": "Galaxy S26 Ultra", "model": "", "v": "16.0.0", "w": 384, "h": 832, "dpr": 2.8125, "mm": [78.1, 163.6], "side": 2.4, "corner": 26, "top": 34, "cut": hole(20.0, 19.0), "metals": ["black", "violet", "sky", "white"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-a57", "name": "Galaxy A57", "model": "", "v": "16.0.0", "w": 384, "h": 832, "dpr": 2.8125, "mm": [76.8, 161.5], "side": 2.7, "corner": 30, "top": 34, "cut": hole(20.0, 19.0), "chin": 0.4, "metals": ["navy", "lavender", "gray"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-a17", "name": "Galaxy A17 5G", "model": "", "v": "16.0.0", "w": 384, "h": 832, "dpr": 2.8125, "mm": [77.9, 164.4], "side": 3.5, "corner": 24, "top": 30, "cut": drop(), "chin": 1.5, "metals": ["graphite", "gray"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-a07", "name": "Galaxy A07", "model": "", "v": "16.0.0", "w": 360, "h": 800, "dpr": 2, "mm": [77.4, 167.4], "side": 3.6, "corner": 22, "top": 28, "cut": drop(), "chin": 1.6, "metals": ["graphite", "gray", "lavender"], "est": true }),
        ),
        // Folded shut, the hinge is on top and the two cameras look out through the lower right corner of the cover screen. Pages run under them.
        // Where the lenses sit is measured from Samsung's own picture, in CSS pixels: across, down, radius. The last one is the light.
        droid(
            json!({ "id": "galaxy-z-flip8-closed", "name": "Galaxy Z Flip8", "note": "closed", "model": "", "w": 474, "h": 524, "dpr": 2, "mm": [75.4, 85.7], "side": 2.77, "chin": -1.47, "hinge": 4.2, "corner": [7, 7, 28, 28], "round": [12, 12, 46, 46], "top": 28, "cut": { "kind": "lenses", "at": [[422, 472, 45], [325, 472, 45], [244, 470, 15]] }, "keys": [["r", 44.7, 20, "rocker"], ["r", 22.2, 10.5, "power"]], "flip": true, "metals": ["graphite", "cream", "pink"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-z-flip8", "name": "Galaxy Z Flip8", "note": "open", "model": "", "w": 360, "h": 840, "dpr": 3, "mm": [75.4, 166.9], "side": 3.2, "corner": 24, "top": 34, "cut": hole(18.0, 18.0), "crease": "across", "flip": true, "metals": ["graphite", "cream", "pink"], "est": true }),
        ),
        droid(
            json!({ "id": "galaxy-z-fold8-ultra", "name": "Galaxy Z Fold8 Ultra", "note": "closed", "model": "", "w": 412, "h": 960, "dpr": 2.625, "mm": [72.8, 158.4], "side": 3.9, "corner": 10, "round": 22, "top": 34, "cut": hole(20.0, 20.0), "metals": ["graphite", "cream", "violet"], "est": true }),
        ),
        tab(
            json!({ "id": "galaxy-z-fold8-ultra-open", "name": "Galaxy Z Fold8 Ultra", "note": "open", "model": "", "w": 860, "h": 954, "dpr": 2.625, "mm": [143.2, 158.4], "side": 3.6, "corner": 10, "round": 26, "top": 34, "cut": hole_at(20.0, 20.0, 645.0), "keys": SAMSUNG, "fold": true, "metals": ["graphite", "cream", "violet"], "est": true }),
        ),
    ]
}

fn xiaomi() -> Vec<Value> {
    vec![droid(
        json!({ "id": "redmi-note-15-pro", "name": "Redmi Note 15 Pro", "model": "", "v": "15.0.0", "w": 393, "h": 870, "dpr": 2.75, "mm": [76.3, 163.2], "side": 3.2, "corner": 28, "top": 36, "cut": hole(20.0, 20.0), "keys": [["r", 62, 11, "power"], ["r", 43, 19, "rocker"]], "metals": ["graphite", "blue", "gold"], "est": true }),
    )]
}

fn android_tablets() -> Vec<Value> {
    [
        json!({ "id": "pixel-tablet", "name": "Pixel Tablet", "model": "Pixel Tablet", "w": 800, "h": 1280, "dpr": 2, "mm": [169, 258], "side": 11, "corner": 14, "round": 72, "top": 36, "roomy": true, "metals": ["fog", "obsidian"] }),
        json!({ "id": "galaxy-tab-s12-ultra", "name": "Galaxy Tab S12 Ultra", "model": "", "w": 924, "h": 1480, "dpr": 2, "mm": [208.5, 326.3], "side": 6, "corner": 12, "round": 42, "roomy": true, "metals": ["gray", "silver"], "est": true }),
        json!({ "id": "galaxy-tab-s11", "name": "Galaxy Tab S11", "model": "", "w": 800, "h": 1280, "dpr": 2, "mm": [165.3, 253.8], "side": 8.5, "corner": 12, "round": 50, "roomy": true, "metals": ["gray", "silver"], "est": true }),
        json!({ "id": "galaxy-tab-a11-plus", "name": "Galaxy Tab A11+", "model": "", "v": "16.0.0", "w": 800, "h": 1280, "dpr": 1.5, "mm": [168.7, 257.1], "side": 10.2, "corner": 10, "round": 50, "metals": ["gray", "silver"], "est": true }),
    ]
    .map(tab)
    .into()
}

/// All of them, each with the heading it stands under. The first one is what a new phone window starts with.
pub(super) fn read() -> Vec<(&'static str, Device)> {
    let groups = [
        ("iPhone", iphones()),
        ("iPad", ipads()),
        ("Google Pixel", google()),
        ("Samsung Galaxy", galaxy()),
        ("Xiaomi", xiaomi()),
        ("Android tablets", android_tablets()),
    ];
    groups.into_iter().flat_map(|(name, rows)| rows.into_iter().map(move |row| (name, device(row)))).collect()
}

/// These rows are our own and a test reads every one of them, so a mistake stops the test and never the app.
fn device(row: Value) -> Device {
    let row = whole(row);
    match serde_json::from_value::<Device>(row.clone()) {
        Ok(d) => Device { json: row, ..d },
        Err(e) => panic!("The row of {} is not right: {e}", row["id"]),
    }
}

/// Whole numbers without `.0`, as the original writes them.
fn whole(value: Value) -> Value {
    match value {
        Value::Number(n) => number(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(list) => list.into_iter().map(whole).collect(),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, whole(v))).collect()),
        other => other,
    }
}
