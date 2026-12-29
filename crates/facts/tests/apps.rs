//! The apps that run on a machine, compared with what the original finds in the same answers.
mod help;
use base::machine::Kind;
use facts::apps::{list_apps, parse_apps};
use help::{Pretend, compare, json, saved, unhex};
use serde_json::{Value, json};

const NOW: f64 = 1_798_362_000_123.0; // the time in the saved answers

#[test]
fn finds_the_same_apps() {
    let (threw, rows): (Vec<_>, Vec<_>) = saved("apps.json").into_iter().partition(|r| r[2].is_string());
    compare("apps", rows.iter().map(|r| (r[0].as_str().unwrap().into(), json(parse_apps(r[0].as_str().unwrap(), NOW)), r[1].clone())));
    // Where the original gives up on the whole list, it is always for a line that ends before the address. Here only that line is left out.
    println!("the original gave up on {}", threw.len());
    for r in threw {
        assert_eq!(r[2], "Cannot read properties of undefined (reading 'match')");
        parse_apps(r[0].as_str().unwrap(), NOW);
    }
}

#[tokio::test]
async fn asks_a_machine() {
    let mut rows = Vec::new();
    for r in saved("apps-asked.json") {
        let machine = Pretend { code: r["code"].as_u64().map(|c| c as u32), ..Pretend::says(unhex(r["bytes"].as_str().unwrap())) };
        let got = match list_apps(&machine).await {
            Ok(apps) => json!({ "got": apps }),
            Err(fault) => json!({ "error": fault.words }),
        };
        let part = |key: &str| r.get(key).map(|v| json!({ key: v }));
        rows.push((String::from_utf8_lossy(&machine.answer).into_owned(), got, part("got").or(part("error")).unwrap()));
    }
    compare("apps over a connection", rows);
}

#[tokio::test]
async fn says_why_there_is_no_list() {
    let fault = list_apps(&Pretend { down: true, ..Pretend::default() }).await.unwrap_err();
    assert_eq!((fault.kind, fault.words.as_str()), (Kind::Down, "could not list ports on the server (exit 255)"));
}

/// The original's own test: how much memory each holds and how long it has been up, on Linux and on a Mac.
#[test]
fn reads_memory_and_age() {
    let linux = "ss\nLISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:((\"node\",pid=2211,fd=21))\n==\n2211\tnode\nlrwxrwxrwx 1 ana ana 0 Jan 1 10:00 /proc/2211/cwd -> /home/ana/shop\n   2211  84000  3-04:05:06\nhome /home/ana\n";
    let mac = "lsof\np512\ncnode\nn127.0.0.1:3000\n==\np512\nfcwd\nn/Users/ana/shop\n  512  45000    26:10\nhome /Users/ana\n";
    let (linux, mac) = (&parse_apps(linux, NOW)[0], &parse_apps(mac, NOW)[0]);
    let ago = |since: Option<f64>| (NOW - since.unwrap()) / 1000.0;
    assert_eq!((linux.memory, ago(linux.since)), (Some(84000.0 * 1024.0), 3.0 * 86400.0 + 4.0 * 3600.0 + 5.0 * 60.0 + 6.0));
    assert_eq!((mac.memory, ago(mac.since)), (Some(45000.0 * 1024.0), 26.0 * 60.0 + 10.0));
    assert!(linux.likely && linux.folder == "shop" && mac.folder == "shop" && linux.port() == Some(3000));
}

/// What the screens read as `here.apps[]`.
#[test]
fn is_written_the_way_the_screens_read_it() {
    let list = "ss\nLISTEN 0 1 127.0.0.1:3000 x users:((\"node\",pid=7,fd=1))\nLISTEN 0 1 0.0.0.0:22 x\n==\n7\tnode\n/proc/7/cwd -> /home/ana/shop\n7 84000 0:01\nhome /home/ana\n";
    let text = serde_json::to_string(&parse_apps(list, NOW)).unwrap();
    assert_eq!(
        text,
        r#"[{"port":22,"pid":null,"name":"","folder":"","path":"","memory":null,"since":null,"likely":false},{"port":3000,"pid":"7","name":"node","folder":"shop","path":"~/shop","memory":86016000,"since":1798361999123,"likely":true}]"#
    );
}

/// The most a server can send, as awkward as it can be made. It must not take longer than its size explains.
#[test]
fn stays_quick_with_a_server_gone_wild() {
    let most = base::machine::MOST;
    for (start, line) in [
        ("ss\n", "LISTEN 0 1 127.0.0.1:99999 x users:((\"node\",pid=1,fd=1))\n"),
        ("ss\n", "\n"),
        ("lsof\n", "p1\nn[::1%%%%%%]:1\n"),
        ("lsof\n==\n", "/proc/1/cwd -> /proc/1/cwd -> \r"),
        ("ss\n==\n", "1 1 "),
        ("ss\n==\n", " "),
    ] {
        let mut text = String::from(start);
        text.push_str(&line.repeat((most - text.len()) / line.len()));
        let began = std::time::Instant::now();
        let _: Value = json(parse_apps(&text, NOW));
        println!("{line:?}: {:?}", began.elapsed());
        assert!(began.elapsed().as_secs() < 20);
    }
}
