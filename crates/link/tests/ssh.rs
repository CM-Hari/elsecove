//! The login against a private sshd on this computer. See help/sshd.rs.
//! With `--features direct` the same tests check the login that Windows uses. What only one of the two can do is tested here with a mark, or in direct.rs.
// It needs an sshd here. On a Mac or Linux it tests the login of Windows too.
#![cfg(unix)]
mod help;
use base::machine::{Fault, Kind, MOST, Machine, Output};
use help::{Temporary, soon, sshd::*, until};
use link::{News, Options, SshLink, State};
use std::{
    fs,
    hash::{DefaultHasher, Hasher},
    net::Ipv4Addr,
    sync::{Arc, atomic::Ordering::SeqCst},
    time::{Duration, Instant},
};
#[cfg(not(feature = "direct"))]
use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Stdio},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{Barrier, Semaphore},
};

/// What sshd itself says to a new connection, read through the link.
async fn banner(link: &SshLink, port: u16) -> String {
    let mut wire = soon(link.open("localhost", port)).await.unwrap();
    let mut got = [0; 8];
    soon(wire.read_exact(&mut got)).await.unwrap();
    String::from_utf8_lossy(&got).into_owned()
}

#[cfg(not(feature = "direct"))]
fn socket(link: &SshLink) -> PathBuf {
    let args = link.shell_args();
    PathBuf::from(&args[args.iter().position(|a| a == "-S").unwrap() + 1])
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_and_ports_work_over_one_login() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    assert!(link.up() && link.reconnects() == 0);
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    let done = soon(link.run("cat; echo oh >&2; exit 3", Some(b"in"), MOST)).await.unwrap();
    assert_eq!(done, Output { code: Some(3), out: b"in".into(), errors: b"oh\n".into() });
    assert_eq!(soon(link.run("cat", None, MOST)).await.unwrap(), Output { code: Some(0), ..Output::default() });
    let nothing = soon(link.open("localhost", free_port())).await.err().unwrap();
    assert_eq!((nothing.kind, nothing.words.as_str()), (Kind::Open(2), "Connection refused"));
    // A megabyte each way at the same time.
    let big = vec![b'x'; 1 << 20];
    assert_eq!(soon(link.run("cat", Some(&big), MOST)).await.unwrap().out.len(), big.len());
    // One login for all of it.
    assert_eq!(sshd.log().matches("Accepted publickey").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_goes_on_can_be_fed_and_ends_when_it_is_dropped() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    let mut echo = soon(link.start("while read -r l; do echo \"<$l>\"; done; exit 4")).await.unwrap();
    for word in ["one", "two"] {
        echo.wire.write_all(format!("{word}\n").as_bytes()).await.unwrap();
        let mut got = vec![0; word.len() + 3];
        soon(echo.wire.read_exact(&mut got)).await.unwrap();
        assert_eq!(got, format!("<{word}>\n").as_bytes());
    }
    echo.wire.shutdown().await.unwrap();
    assert_eq!(soon(echo.ended).await, Some(4));

    // One that prints nothing would go on for ever if only its channel was closed.
    let dir = Temporary::new();
    let file = dir.path().join("pid");
    let quiet = soon(link.start(&format!("echo $$ > '{}'; exec sleep 1000", file.display()))).await.unwrap();
    let pid = || fs::read_to_string(&file).ok().and_then(|s| s.trim().parse::<u32>().ok());
    until("it runs", || pid().is_some()).await;
    assert!(alive(pid().unwrap()));
    drop(quiet);
    until("it is stopped", || !alive(pid().unwrap())).await;

    // One that never stops printing is cut off.
    let wild = soon(link.run("yes", None, 100_000)).await.unwrap();
    assert!(wild.code.is_none() && wild.out.len() == 100_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn hundreds_of_connections_at_once_do_not_mix() {
    let sshd = Sshd::new().await;
    let link = Arc::new(sshd.link().await);
    let echo = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = echo.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut c, _)) = echo.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = c.split();
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
        }
    });
    // One that nobody reads, to see that it does not hold up the rest.
    let mut stuck = soon(link.open("127.0.0.1", port)).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_millis(500), stuck.write_all(&vec![0; 16 << 20])).await;
    // They open 50 at a time, because a Mac keeps only 128 new connections waiting for a server. Then all 200 send and receive at once.
    let (opening, ready) = (Arc::new(Semaphore::new(50)), Arc::new(Barrier::new(200)));
    let all: Vec<_> = (0..200u32)
        .map(|i| {
            let (link, opening, ready) = (link.clone(), opening.clone(), ready.clone());
            tokio::spawn(async move {
                let turn = opening.acquire_owned().await.unwrap();
                let wire = link.open("127.0.0.1", port).await.unwrap();
                drop(turn);
                ready.wait().await;
                let sent: Vec<u8> = (0..50_000u32).flat_map(|n| (n ^ i.wrapping_mul(0x9e37_79b9)).to_le_bytes()).collect();
                let (mut r, mut w) = tokio::io::split(wire);
                let mut got = vec![0; sent.len()];
                let (a, b) = tokio::join!(w.write_all(&sent), r.read_exact(&mut got));
                a.unwrap();
                b.unwrap();
                assert!(got == sent, "connection {i} got something else");
            })
        })
        .collect();
    for one in all {
        soon(one).await.unwrap();
    }
    drop(stuck);
    assert!(link.up());
}

/// Data that looks random, the same each time.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_4f6c_dd1d_u64;
    let step = |_| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x.to_le_bytes()
    };
    (0..n / 8).flat_map(step).collect()
}

async fn transfer(rounds: usize) -> (f64, f64) {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    let block = Arc::new(noise(1 << 20));
    let total = rounds << 20;
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = server.local_addr().unwrap().port();
    let source = block.clone();
    // First it sends, then it receives and answers with the hash of what came.
    let far = tokio::spawn(async move {
        let (mut c, _) = server.accept().await.unwrap();
        for i in 0..rounds {
            c.write_all(&(i as u64).to_le_bytes()).await.unwrap();
            c.write_all(&source[8..]).await.unwrap();
        }
        drop(c);
        let (mut c, _) = server.accept().await.unwrap();
        let hash = digest(&mut c, rounds << 20).await;
        c.write_all(&hash.to_le_bytes()).await.unwrap();
    });
    let mut expected = DefaultHasher::new();
    for i in 0..rounds {
        expected.write(&(i as u64).to_le_bytes());
        expected.write(&block[8..]);
    }
    let expected = expected.finish();

    let start = Instant::now();
    let mut wire = link.open("127.0.0.1", port).await.unwrap();
    assert_eq!(digest(&mut wire, total).await, expected);
    assert_eq!(wire.read(&mut [0]).await.unwrap(), 0);
    let down = (total as f64 / 1e6) / start.elapsed().as_secs_f64();

    let start = Instant::now();
    let mut wire = link.open("127.0.0.1", port).await.unwrap();
    for i in 0..rounds {
        wire.write_all(&(i as u64).to_le_bytes()).await.unwrap();
        wire.write_all(&block[8..]).await.unwrap();
    }
    assert_eq!(wire.read_u64_le().await.unwrap(), expected);
    let up = (total as f64 / 1e6) / start.elapsed().as_secs_f64();
    far.await.unwrap();
    println!("{} MB: {down:.0} MB/s from the server, {up:.0} MB/s to it", total >> 20);
    (down, up)
}

async fn digest(from: &mut (impl AsyncReadExt + Unpin), total: usize) -> u64 {
    let (mut hash, mut buf, mut left) = (DefaultHasher::new(), vec![0; 256 << 10], total);
    while left > 0 {
        let most = buf.len().min(left);
        let n = from.read(&mut buf[..most]).await.unwrap();
        assert!(n > 0, "{left} bytes are missing");
        hash.write(&buf[..n]);
        left -= n;
    }
    hash.finish()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_transfer_arrives_unchanged() {
    transfer(64).await;
}

/// Run it with: ./dev test -p link --release --test ssh -- --ignored speed --nocapture
#[tokio::test(flavor = "multi_thread")]
#[ignore = "only to measure"]
async fn speed() {
    for _ in 0..3 {
        transfer(1024).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_login_is_noticed_and_made_again() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    let mut news = link.news();
    let mut wire = link.open("127.0.0.1", sshd.port).await.unwrap();
    #[cfg(not(feature = "direct"))]
    let (first, shell) = (link.pid(), link.shell_args());
    match link.pid() {
        Some(pid) => signal(pid as i32, "-KILL"),
        None => sshd.sessions().iter().for_each(|p| signal(*p, "-KILL")),
    }
    assert_eq!(hear(&mut news, |_| true).await, News::Down);
    let lost = soon(async {
        let mut rest = Vec::new();
        wire.read_to_end(&mut rest).await.unwrap_err()
    })
    .await;
    assert_eq!(lost.to_string(), "SSH connection lost");
    assert!(!link.up() && link.state() == State::Down);
    let lost = Fault::new(Kind::Down, "SSH connection lost");
    assert_eq!(link.open("localhost", sshd.port).await.err(), Some(lost.clone()));
    assert_eq!(link.run("true", None, MOST).await.err(), Some(lost));
    assert_eq!(hear(&mut news, |_| true).await, News::Up);
    assert_eq!(link.reconnects(), 1);
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");

    #[cfg(not(feature = "direct"))]
    {
        assert_ne!(link.pid(), first);
        // A terminal of the old login fails, and does not quietly log in again.
        let logins = || sshd.log().matches("Accepted publickey").count();
        assert_eq!(logins(), 2);
        let old = tokio::process::Command::new("ssh").args(shell).stdin(Stdio::null()).output();
        assert_eq!((soon(old).await.unwrap().status.code(), logins()), (Some(255), 2));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_is_away_is_tried_again_until_it_is_back() {
    let mut sshd = Sshd::new().await;
    let link = sshd.link().await;
    let mut news = link.news();
    let old = sshd.sessions();
    sshd.stop();
    match link.pid() {
        Some(pid) => signal(pid as i32, "-KILL"),
        None => old.iter().for_each(|p| signal(*p, "-KILL")),
    }
    let News::Retry(why) = hear(&mut news, |n| *n != News::Down).await else { panic!("it cannot be back") };
    assert!(why.starts_with("ssh could not connect: ") && why.contains("Connection refused"), "{why}");
    sshd.run().await;
    hear(&mut news, |n| *n == News::Up).await;
    assert!(link.reconnects() >= 2);
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
}

#[cfg(not(feature = "direct"))]
#[tokio::test(flavor = "multi_thread")]
async fn stopping_logs_out_and_leaves_nothing_behind() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    let pid = link.pid().unwrap();
    let socket = socket(&link);
    let folder = socket.parent().unwrap().to_owned();
    assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
    assert!(socket.exists() && socket.as_os_str().len() + 17 < 104);
    link.stop();
    assert!(!folder.exists() && !link.up());
    until("ssh is gone", || !alive(pid)).await;
    until("the server sees it", || sshd.sessions().is_empty()).await;
    assert_eq!(link.open("localhost", 1).await.err().map(|f| f.kind), Some(Kind::Down));
    assert_eq!(link.run("true", None, MOST).await.err().map(|f| f.kind), Some(Kind::Down));
    tokio::time::sleep(Duration::from_millis(600)).await; // it must not come back
    assert!(sshd.sessions().is_empty() && link.pid().is_none());

    let link = sshd.link().await;
    let pid = link.pid().unwrap();
    drop(link);
    until("dropping it is enough", || !alive(pid)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_under_way_can_be_stopped() {
    // A server that takes the connection and never says a word.
    let mute = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let sshd = Sshd::new().await;
    let args = [vec!["-o".into(), format!("Port={}", mute.local_addr().unwrap().port())], sshd.args()].concat();
    let link = Arc::new(SshLink::new("direct", Options { args, batch: true, ..Options::default() }).unwrap());
    let start = tokio::spawn({
        let link = link.clone();
        async move { link.connect().await }
    });
    let (mut wire, _) = soon(mute.accept()).await.unwrap();
    link.stop();
    assert_eq!(soon(start).await.unwrap(), Err(Fault::new(Kind::Other, "stopped")));
    let mut said = Vec::new();
    let _ = soon(wire.read_to_end(&mut said)).await; // ends when ssh is gone
    assert_eq!(link.connect().await, Err(Fault::new(Kind::Other, "stopped")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_that_takes_too_long_is_given_up() {
    let mute = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let sshd = Sshd::new().await;
    let args = [vec!["-o".into(), format!("Port={}", mute.local_addr().unwrap().port())], sshd.args()].concat();
    let options = Options { args, batch: true, connect_timeout: Duration::from_millis(400), ..Options::default() };
    let link = SshLink::new("direct", options).unwrap();
    assert_eq!(soon(link.connect()).await, Err(Fault::new(Kind::Timeout, "ssh timed out")));
}

#[tokio::test(flavor = "multi_thread")]
async fn after_sleep_a_dead_connection_is_found_at_once() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    let mut news = link.news();
    link.check().await;
    assert!(link.up() && link.reconnects() == 0); // a good one is left alone
    let frozen = sshd.sessions();
    assert!(!frozen.is_empty());
    frozen.iter().for_each(|p| signal(*p, "-STOP"));
    let start = Instant::now();
    link.check_within(Duration::from_millis(500)).await;
    hear(&mut news, |n| *n == News::Down).await;
    assert!(start.elapsed() < Duration::from_secs(2));
    hear(&mut news, |n| *n == News::Up).await;
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    for p in frozen {
        signal(p, "-CONT");
        signal(p, "-TERM");
    }
}

async fn frozen(alive_interval: u32) -> Duration {
    let sshd = Sshd::new().await;
    let link = SshLink::new("direct", Options { alive_interval, ..sshd.options() }).unwrap();
    soon(link.connect()).await.unwrap();
    let mut news = link.news();
    let frozen = sshd.sessions();
    frozen.iter().for_each(|p| signal(*p, "-STOP"));
    let start = Instant::now();
    let (waiting, _) = tokio::join!(link.open("localhost", sshd.port), hear(&mut news, |n| *n == News::Down));
    let waiting = waiting.err().unwrap().kind;
    assert!(matches!(waiting, Kind::Down | Kind::Timeout), "{waiting:?}");
    hear(&mut news, |n| *n == News::Up).await;
    let took = start.elapsed();
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    for p in frozen {
        signal(p, "-CONT");
        signal(p, "-TERM");
    }
    println!("working again after {:.1} s", took.as_secs_f32());
    took
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frozen_connection_is_noticed_and_replaced() {
    assert!(frozen(1).await < Duration::from_secs(10));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes 20 s: the same with the usual interval"]
async fn a_frozen_connection_is_noticed_with_the_usual_interval() {
    assert!(frozen(5).await < Duration::from_secs(30));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_only_trickles_is_swapped_for_a_good_one() {
    let sshd = Sshd::new().await;
    let route = Route::new(sshd.port, &[0, 1], u32::MAX).await;
    let link = SshLink::new("direct", route.options(&sshd, Duration::from_millis(600))).unwrap();
    soon(link.connect()).await.unwrap();
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    assert_eq!((route.seen.load(SeqCst), link.replaced()), (3, 1));
    until("the others are closed", || route.open.load(SeqCst) == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_connection_is_kept_when_no_second_login_is_possible() {
    let sshd = Sshd::new().await;
    let route = Route::new(sshd.port, &[0], 1).await;
    let link = SshLink::new("direct", route.options(&sshd, Duration::from_millis(600))).unwrap();
    soon(link.connect()).await.unwrap();
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    assert_eq!((route.seen.load(SeqCst), link.replaced()), (2, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_good_connection_is_used_straight_away() {
    let sshd = Sshd::new().await;
    let route = Route::new(sshd.port, &[], u32::MAX).await;
    let link = SshLink::new("direct", route.options(&sshd, Duration::from_millis(2500))).unwrap();
    let start = Instant::now();
    soon(link.connect()).await.unwrap();
    assert!(start.elapsed() < Duration::from_millis(2500));
    assert_eq!((route.seen.load(SeqCst), link.replaced()), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jump_host_from_the_config_works() {
    let sshd = Sshd::new().await;
    let link = SshLink::new("viajump", sshd.options()).unwrap();
    soon(link.connect()).await.unwrap();
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    drop(link);
    until("both logins are closed", || sshd.sessions().is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_host_key_stops_the_connection() {
    let sshd = Sshd::new().await;
    let other = fs::read_to_string(sshd.dir.path().join("user.pub")).unwrap();
    fs::write(sshd.dir.path().join("known_hosts"), format!("[127.0.0.1]:{} {other}", sshd.port)).unwrap();
    let link = SshLink::new("direct", sshd.options()).unwrap();
    let why = soon(link.connect()).await.unwrap_err().words;
    assert!(why.starts_with("ssh could not connect: ") && why.contains("Host key verification failed"), "{why}");
}

#[cfg(not(feature = "direct"))]
#[tokio::test(flavor = "multi_thread")]
async fn the_app_answers_what_ssh_asks() {
    let sshd = Sshd::with("", "open sesame").await;
    // Without anyone to ask, it fails.
    let link = SshLink::new("direct", sshd.options()).unwrap();
    assert!(soon(link.connect()).await.unwrap_err().words.contains("Permission denied"));
    // The app's helper program, played by a script that also counts how often it is asked.
    let (helper, asked) = (sshd.dir.path().join("helper"), sshd.dir.path().join("asked"));
    fs::write(&helper, "#!/bin/sh\necho \"$1\" >> \"$ASKED\"\necho 'open sesame'\n").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    let env = [("SSH_ASKPASS", helper.display().to_string()), ("SSH_ASKPASS_REQUIRE", "force".into()), ("ASKED", asked.display().to_string())];
    let env = Some(env.map(|(k, v)| (k.to_string(), v)).to_vec());
    let link = SshLink::new("direct", Options { env, batch: false, ..sshd.options() }).unwrap();
    soon(link.connect()).await.unwrap();
    assert_eq!(banner(&link, sshd.port).await, "SSH-2.0-");
    let asked = fs::read_to_string(asked).unwrap();
    assert!(asked.lines().count() == 1 && asked.contains("passphrase"), "{asked}");
}

#[cfg(not(feature = "direct"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_opens_on_the_same_login() {
    // The server runs this instead of the person's own shell, which would write to their history.
    let sshd = Sshd::with("ForceCommand if [ -t 0 ]; then echo a terminal; exit 7; else sh -c \"$SSH_ORIGINAL_COMMAND\"; fi", "").await;
    let link = sshd.link().await;
    let shell = tokio::process::Command::new("ssh").args(link.shell_args()).stdin(Stdio::null()).output();
    let shell = soon(shell).await.unwrap();
    assert_eq!((String::from_utf8_lossy(&shell.stdout).trim(), shell.status.code()), ("a terminal", Some(7)));
    assert_eq!(sshd.log().matches("Accepted publickey").count(), 1);
}

#[cfg(not(feature = "direct"))]
/// Starts this same program again as an app that logs in and then ends in a bad way. Returns its ssh and the control socket.
async fn crashed(sshd: &Sshd, how: &str) -> (u32, PathBuf) {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", "crash", "--ignored", "--nocapture"]).env("CRASH", how).env("CRASH_ARGS", sshd.args().join(" ")).stderr(Stdio::null());
    let out = tokio::task::spawn_blocking(move || child.output().unwrap()).await.unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let after = |word: &str| said.lines().find_map(|l| l.strip_prefix(word)).expect("it logged in").to_string();
    (after("pid ").parse().unwrap(), after("socket ").into())
}

#[cfg(not(feature = "direct"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_of_the_app_does_not_leave_ssh_logged_in() {
    for how in ["panic", "exit"] {
        let sshd = Sshd::new().await;
        let (pid, socket) = crashed(&sshd, how).await;
        until("its ssh is gone", || !alive(pid)).await;
        until("the server sees it", || sshd.sessions().is_empty()).await;
        assert!(!socket.parent().unwrap().exists());
    }
}

#[cfg(not(feature = "direct"))]
/// A known limit, as in the original: nothing in the app can act when it is killed by force.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_killed_by_force_leaves_its_login_until_it_is_told_to_end() {
    let sshd = Sshd::new().await;
    let (pid, socket) = crashed(&sshd, "force").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let stayed = alive(pid);
    let told = Command::new("ssh").args(["-F", "none", "-O", "exit", "-S"]).arg(&socket).arg("direct").stderr(Stdio::null()).status().unwrap();
    until("its ssh is gone", || !alive(pid)).await;
    assert!(stayed && told.success());
    fs::remove_dir_all(socket.parent().unwrap()).unwrap();
}

#[cfg(not(feature = "direct"))]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "started by the tests above"]
async fn crash() {
    let Ok(how) = std::env::var("CRASH") else { return };
    let args = std::env::var("CRASH_ARGS").unwrap().split(' ').map(String::from).collect();
    let link = SshLink::new("direct", Options { args, batch: true, ..Options::default() }).unwrap();
    link.connect().await.unwrap();
    println!("\npid {}\nsocket {}", link.pid().unwrap(), socket(&link).display());
    match how.as_str() {
        "exit" => {
            link::end_all();
            std::process::exit(9);
        }
        "force" => {
            signal(std::process::id() as i32, "-KILL");
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        _ => {}
    }
    panic!("crash");
}

#[tokio::test]
async fn a_host_that_looks_like_an_option_is_refused() {
    for host in ["", "-oProxyCommand=x"] {
        assert_eq!(SshLink::new(host, Options::default()).err(), Some(Fault::new(Kind::Other, "bad ssh host")));
    }
}
