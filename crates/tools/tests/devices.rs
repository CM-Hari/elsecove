//! The devices: every row makes sense, and every sum gives what the original gives.
mod golden;
use golden::{compare, saved};
use serde_json::{Value, json};
use std::collections::HashSet;
use tools::devices::{self, *};

fn flag(v: &Value) -> bool {
    v.as_bool().unwrap()
}

#[test]
fn rows_are_the_originals() {
    compare(saved("devices.json").into_iter().map(|want| {
        let id = want["device"]["id"].as_str().unwrap();
        let d = find(id).unwrap_or_else(|| panic!("{id} is missing"));
        let group = devices::groups().iter().find(|g| g.1.iter().any(|x| x.id == id)).unwrap();
        let suited: Vec<_> = ["safari", "chrome", "brave", "netscape", ""].map(|b| suited(d, b)).into();
        let got = json!({ "group": group.0, "device": d, "edges": edges(d), "folded": folded(d).map(|d| &d.id), "tips": tips(d), "offers": offers(d), "suited": suited });
        (id.to_owned(), got, want.clone())
    }));
}

#[test]
fn pages_sit_where_the_original_puts_them() {
    compare(saved("layouts.json").into_iter().map(|r| {
        let (id, browser) = (r[0].as_str().unwrap(), Browser::from_id(r[1].as_str().unwrap()).unwrap());
        let view = View { turned: flag(&r[2]), folded: flag(&r[3]), cover: flag(&r[4]) };
        (format!("{id} {browser:?} {view:?}"), json!(arrange(device(id), browser, view)), r[5].clone())
    }));
}

#[test]
fn browsers_say_the_same_about_themselves() {
    compare(saved("agents.json").into_iter().map(|r| {
        let (id, browser) = (r[0].as_str().unwrap(), Browser::from_id(r[1].as_str().unwrap()).unwrap());
        (format!("{id} {browser:?}"), json!(agent(device(id), browser)), r[2].clone())
    }));
}

#[test]
fn colours_are_the_originals() {
    compare(saved("metals.json").into_iter().map(|r| (r[0].to_string(), json!(metal(r[0].as_str().unwrap())), r[1].clone())));
}

#[test]
fn the_rest_is_the_originals() {
    compare(saved("device-facts.json").into_iter().map(|r| {
        let what = r[0].as_str().unwrap();
        let got = match what {
            "browsers" => Value::Object(BROWSERS.iter().map(|b| (b.id().to_owned(), json!(b.name()))).collect()),
            "versions" => json!(VERSIONS),
            "first" => json!(first().id),
            "unknown" => json!(device("nokia-3310").id),
            // Devices added since are fine, as long as the original's are all there and in its order.
            "groups" => {
                let known: HashSet<&str> = r[1].as_array().unwrap().iter().flat_map(|g| g[1].as_array().unwrap()).map(|id| id.as_str().unwrap()).collect();
                devices::groups().iter().map(|g| json!([g.0, g.1.iter().map(|d| &d.id).filter(|id| known.contains(id.as_str())).collect::<Vec<_>>()])).collect()
            }
            _ => Value::Null,
        };
        (what.to_owned(), got, r[1].clone())
    }));
}

/// For whoever adds a device: says in words what is wrong with its row.
#[test]
fn every_row_makes_sense() {
    let mut seen = HashSet::new();
    let mut wrong = Vec::new();
    for d in devices::devices() {
        let mut must = |ok: bool, what: &str| {
            if !ok {
                wrong.push(format!("{}: {what}", d.id));
            }
        };
        must(seen.insert(&d.id), "another device has this id");
        must(
            !d.id.is_empty() && d.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "an id has small letters, digits and dashes only",
        );
        must(!d.name.is_empty(), "it has no name");
        must(
            (d.os == Os::Ipados) == d.id.starts_with("ipad") && (d.os == Os::Ios) == d.id.starts_with("iphone"),
            "ids of Apple's devices start with iphone or ipad; the AI tools go by that",
        );
        must(d.w > 200.0 && d.w < d.h && d.h < 2000.0, "w and h are CSS pixels, held upright");
        must((1.0..=4.0).contains(&d.dpr), "dpr is real pixels to a CSS pixel");
        must(d.mm[0] > 40.0 && d.mm[0] < d.mm[1] && d.mm[1] < 400.0, "mm is the width and height of the body in millimetres");
        must((4.0..10.0).contains(&d.per), "per does not fit: check w, mm and side");
        must(d.top >= 0.0 && d.top < 100.0 && d.low >= 0.0 && d.low < 50.0, "top and low are the system's strips in CSS pixels");
        let e = edges(d);
        must([e.l, e.r, e.t, e.b].iter().all(|&x| x > 0.0 && x < 130.0), "the screen does not fit into the body: check w, h, mm and chin");
        must(!d.metals.is_empty() && d.metals.iter().all(|m| metal(m).is_some()), "a colour is missing from METALS");
        let edge = |b: &Button| if b.0 == "l" || b.0 == "r" { d.mm[1] } else { d.mm[0] };
        must(
            d.keys.iter().all(|b| ["l", "r", "t", "b"].contains(&b.0.as_str()) && b.1 - b.2 / 2.0 > 0.0 && b.1 + b.2 / 2.0 < edge(b)),
            "a button is not on its edge",
        );
        must(d.keys.iter().all(|b| ["power", "up", "down", "rocker", "action", "silent", "camera"].contains(&b.3.as_str())), "a button does something unknown");
        must(d.keys.iter().any(|b| b.3 == "power"), "it has no power button");
        must(d.os != Os::Android || !d.v.is_empty(), "an Android device needs its version in v");
        match d.note.as_deref() {
            None => must(!d.fold && !d.flip && d.duo.is_none(), "a device that folds needs a note, closed or open"),
            Some(note @ ("closed" | "open")) => {
                let other = folded(d);
                must(
                    other.is_some_and(|o| o.note.is_some() && o.note.as_deref() != Some(note) && folded(o) == Some(d)),
                    "its other half is missing: same name, other note",
                );
            }
            Some(_) => must(false, "note is closed or open"),
        }
        for browser in BROWSERS {
            for n in 0..8 {
                let a = arrange(d, browser, View { turned: n & 1 > 0, folded: n & 2 > 0, cover: n & 4 > 0 });
                must(
                    a.page.w > 100.0 && a.page.h > 100.0 && a.page.x + a.page.w <= a.width && a.page.y + a.page.h <= a.height && a.difference >= 0.0,
                    "the page does not fit on the screen",
                );
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
