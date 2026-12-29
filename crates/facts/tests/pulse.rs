//! Live numbers of a machine, compared with what the original makes of the same pages.
mod help;
use base::machine::Kind;
use facts::{
    beats::Beats,
    pulse::{Now, OWN_EVERY, Raw, Rest, Times, facts, parse_facts, parse_mac, parse_pulse, watch, watch_own},
};
use help::{Pretend, compare, json, saved};
use serde_json::{Value, json};
use std::{sync::mpsc, time::Duration};
use tokio::time::timeout;

/// The first readings, by their text. A 0 in the other files stands for the first of these.
fn firsts(name: &str) -> (Vec<Value>, impl Fn(&Value) -> String + use<>) {
    let all = saved(name);
    let usual = all[0][0].as_str().unwrap().to_owned();
    (all, move |text| text.as_str().map_or(usual.clone(), Into::into))
}

#[test]
fn reads_linux_the_same() {
    let (all, text) = firsts("pulse-first.json");
    compare("a first look at Linux", all.iter().map(|r| (text(&r[0]), json(parse_pulse(&text(&r[0]), None)), r[1].clone())));
    let rows = saved("pulse.json").into_iter().map(|r| {
        let (first, second) = (text(&r[0]), r[1].as_str().unwrap());
        let last = parse_pulse(&first, None).map(|f| f.raw);
        (format!("{second}\n--- after ---\n{first}"), json(parse_pulse(second, last.as_ref())), r[2].clone())
    });
    compare("pulse of Linux", rows);
}

fn rest(v: &Value) -> Rest {
    let n = |v: &Value| v.as_f64().unwrap();
    let cpus = v["cpus"].as_array().unwrap().iter().map(|c| Times {
        user: n(&c["user"]),
        nice: n(&c["nice"]),
        sys: n(&c["sys"]),
        idle: n(&c["idle"]),
        irq: n(&c["irq"]),
    });
    Rest { cpus: cpus.collect(), total: n(&v["total"]), t: n(&v["t"]) }
}

#[test]
fn reads_a_mac_the_same() {
    let (all, text) = firsts("pulse-mac-first.json");
    compare("a first look at a Mac", all.iter().map(|r| (text(&r[0]), json(parse_mac(&text(&r[0]), &rest(&r[1]), None)), r[2].clone())));
    let usual = rest(&all[0][1]); // the same in every row
    let rows = saved("pulse-mac.json").into_iter().map(|r| {
        let (first, second) = (text(&r[0]), r[1].as_str().unwrap());
        let last = parse_mac(&first, &usual, None).raw;
        (format!("{second}\n--- after ---\n{first}"), json(parse_mac(second, &rest(&r[2]), Some(&last))), r[3].clone())
    });
    compare("pulse of a Mac", rows);
}

#[test]
fn reads_what_kind_of_machine_it_is() {
    let rows = saved("facts.json");
    compare("facts", rows.iter().map(|r| (r[0].as_str().unwrap().into(), json(parse_facts(r[0].as_str().unwrap())), r[1].clone())));
    let f = parse_facts(rows[0][0].as_str().unwrap());
    assert_eq!((f.word("os"), f.number("cores"), f.word("cores"), f.number("os")), (Some("Debian GNU/Linux 13 (trixie)"), Some(4.0), None, None));
}

#[tokio::test]
async fn follows_a_loop() {
    let mut rows = Vec::new();
    for r in saved("pulse-loop.json") {
        let machine = Pretend { bit: r[1].as_u64().unwrap() as usize, ..Pretend::says(r[0].as_str().unwrap()) };
        let (tell, told) = mpsc::channel::<Now>();
        let mut watching = watch(&machine, 2, move |now| tell.send(now).unwrap()).await.unwrap();
        assert_eq!((watching.ended().await, watching.ended().await), (Some(0), Some(0)));
        rows.push((format!("{} at a time: {}", r[1], r[0]), json(told.iter().collect::<Vec<_>>()), r[2].clone()));
    }
    compare("a loop that goes on", rows);
    let fault = watch(&Pretend { down: true, ..Pretend::default() }, 2, |_| {}).await.err().unwrap();
    assert_eq!(fault.kind, Kind::Down);
    assert_eq!(facts(&Pretend { down: true, ..Pretend::default() }).await.unwrap_err().kind, Kind::Down);
}

/// A server that never ends a reading, or ends millions of empty ones, costs no more than what it sends.
#[tokio::test]
async fn stays_quick_with_a_server_gone_wild() {
    for (part, times, bit) in
        [("x", 6 << 20, 0), ("@end\n", 1 << 20, 0), ("@uptime\n1\n@stat\nx\n@end\n", 1 << 17, 0), ("@stat\n", 1 << 20, 0), ("x", 1 << 18, 1)]
    {
        let machine = Pretend { bit, ..Pretend::says(part.repeat(times)) };
        let began = std::time::Instant::now();
        let mut watching = watch(&machine, 2, |_| {}).await.unwrap();
        timeout(Duration::from_secs(20), watching.ended()).await.unwrap();
        println!("{part:?}: {:?}", began.elapsed());
    }
}

/// The original's own test: processor, memory as Activity Monitor counts it, and network without the ones that lead nowhere.
#[test]
fn counts_a_mac_like_activity_monitor() {
    let text = |i: u32, o: u32| {
        format!(
            "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free: 5000.\nAnonymous pages: 400000.\nPages purgeable: 10000.\nPages wired down: 150000.\nPages occupied by compressor: 60000.\nlo0        16384 <Link#1>                          900     0   99999999      900     0   99999999     0\nen0        1500  <Link#14>   aa:bb:cc:dd:ee:ff    1000     0     {i}      900     0     {o}     0\nen0        1500  10.0.0/24     10.0.0.4           1000     -     {i}      900     -     {o}     -\nutun3      1380  <Link#20>                          10     0     555555       10     0     555555     0\n"
        )
    };
    let at = |user: f64, idle: f64, t: f64| Rest { cpus: vec![Times { user, idle, ..Times::default() }; 2], total: 17179869184.0, t };
    let first = parse_mac(&text(1000000, 500000), &at(1000.0, 9000.0, 100.0), None);
    let now = parse_mac(&text(3000000, 700000), &at(1250.0, 9750.0, 102.0), Some(&first.raw)).now.unwrap();
    let memory = now.memory.unwrap();
    assert_eq!((now.cpu, now.cores.len(), memory.used, memory.total), (0.25, 2, 600000.0 * 16384.0, Some(17179869184.0)));
    assert_eq!((now.net.inward, now.net.out), (1e6, 1e5));
}

/// The original's own test: the same reading from /proc.
#[test]
fn counts_linux_from_its_pages() {
    let at = |busy: u32, idle: u32, i: u32, t: u32| {
        format!(
            "@uptime\n{t}.00 1.0\n@stat\ncpu {} 0 0 {} 0 0 0 0 0 0\ncpu0 {busy} 0 0 {idle} 0 0 0 0 0 0\ncpu1 {busy} 0 0 {idle} 0 0 0 0 0 0\n@meminfo\nMemTotal: 8000 kB\nMemAvailable: 6000 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n@loadavg\n0.5 0.4 0.3 1/200 999\n@dev\nInter-|\n face |\n  eth0: {i} 1 0 0 0 0 0 0 {} 1 0 0 0 0 0 0\n@diskstats\n",
            busy * 2,
            idle * 2,
            i / 2
        )
    };
    let first = parse_pulse(&at(100, 900, 1000, 10), None).unwrap();
    let now = parse_pulse(&at(150, 950, 5000, 12), Some(&first.raw)).unwrap().now.unwrap();
    assert_eq!((now.cpu, now.cores.len(), now.memory.unwrap().used, now.net.inward), (0.5, 2, 2000.0 * 1024.0, 2000.0));
}

/// The original's own test: this computer gives readings that can be true. They are looked at and not kept.
#[tokio::test]
async fn reads_this_computer() {
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
    let mut watching = watch_own(OWN_EVERY, move |now| {
        let _ = tell.send(now);
    });
    for _ in 0..2 {
        let now = timeout(Duration::from_secs(8), told.recv()).await.unwrap().unwrap();
        let memory = now.memory.unwrap();
        assert!((0.0..=1.0).contains(&now.cpu) && now.cores.iter().all(|c| (0.0..=1.0).contains(c)), "a share of the processor");
        assert_eq!(now.cores.len(), help::cores());
        assert!(memory.used > 0.0 && memory.used < memory.total.unwrap(), "some of the memory");
        assert!(now.net.inward >= 0.0 && now.net.out >= 0.0);
    }
    watching.stop();
    assert_eq!(watching.ended().await, None);
    while told.try_recv().is_ok() {}
    assert!(told.recv().await.is_none(), "nothing comes after it was stopped");
}

/// What the screens read as `startPage.machine`, and what the event `pulse` carries.
#[test]
fn keeps_five_minutes_for_the_start_page() {
    let mut beats = Beats::default();
    assert_eq!(serde_json::to_string(&beats).unwrap(), r#"{"beats":[],"now":null}"#);
    let mut now = parse_mac("", &Rest { cpus: vec![Times::default(); 4], total: 1.0, t: 2.0 }, Some(&Raw::default())).now.unwrap();
    for i in 0..400 {
        now.cpu = 0.12;
        beats.add(1_798_348_630_000.0 + f64::from(i) * 2000.0, &now);
    }
    let all = json(&beats);
    assert_eq!((all["beats"].as_array().unwrap().len(), &all["beats"][0]["at"]), (150, &json!(1_798_349_130_000u64)));
    (now.memory, now.net.inward) = (Some(facts::pulse::Room { total: Some(8340000000.0), used: 3420000000.0 }), 1200.0);
    beats.add(1_798_349_430_000.0, &now);
    assert_eq!(
        serde_json::to_string(&beats.latest()).unwrap(),
        r#"{"beats":[{"at":1798349430000,"cpu":0.12}],"now":{"cores":4,"memory":{"total":8340000000,"used":3420000000},"net":{"in":1200,"out":0}}}"#
    );
    beats.clear();
    assert_eq!(beats, Beats::default());
}
