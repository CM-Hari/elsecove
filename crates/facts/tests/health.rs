//! How busy a machine is, compared with what the original makes of the same answers.
mod help;
use facts::health::{health, own_health, parse_health};
use help::{Pretend, compare, json, saved};

#[test]
fn reads_the_same() {
    compare("health", saved("health.json").iter().map(|r| (r[0].as_str().unwrap().into(), json(parse_health(r[0].as_str().unwrap())), r[1].clone())));
}

/// The original's own test: how full the disk is and how much is left, and one without /proc says nothing.
#[tokio::test]
async fn asks_a_machine() {
    let linux = "1.20 0.90 0.80 2/300 4000\n4\nMemTotal: 8000 kB\nMemAvailable: 6000 kB\n/dev/sda1 1000000 640000 360000 64% /\n90000.10 1000.20\nos Debian GNU/Linux 13 (trixie)\n";
    let h = health(&Pretend::says(linux)).await;
    assert_eq!(
        serde_json::to_string(&h).unwrap(),
        r#"{"load":30,"cores":4,"room":{"total":1024000000,"free":368640000},"memory":25,"disk":64,"up":90000.1,"os":"Debian GNU/Linux 13 (trixie)"}"#
    );
    assert_eq!(health(&Pretend::says("Darwin\n")).await, None);
    assert_eq!(health(&Pretend { down: true, ..Pretend::says(linux) }).await, None);
}

/// This computer gives figures that can be true. They are looked at and not kept.
#[tokio::test]
async fn reads_this_computer() {
    let h = own_health().await.unwrap();
    let room = h.room.unwrap();
    assert!((0.0..=100.0).contains(&h.load) && (0.0..=100.0).contains(&h.disk.unwrap()), "shares");
    assert_eq!(h.cores, help::cores() as f64);
    assert!(room.free > 0.0 && room.free < room.total && h.up.unwrap() > 0.0, "a disk and an age");
    assert!(if cfg!(target_os = "macos") { h.memory.is_none() && h.os.starts_with("macOS ") && h.os.matches('.').count() == 2 } else { h.memory.is_some() });
}
