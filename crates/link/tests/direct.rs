//! What only the login of `src/direct` can do, or does in another way. Run it with `--features direct`.
// It needs an sshd here.
#![cfg(unix)]
#![cfg(feature = "direct")]
mod help;
use base::machine::{Fault, Kind, MOST, Machine};
use help::{Temporary, soon, sshd::*, until};
use link::{Ask, Asker, Options, SshLink};
use russh::{
    MethodKind, MethodSet,
    keys::{Algorithm, PrivateKey, PublicKey},
    server::{self, Auth, Msg, Response, Server as _, Session},
};
use std::{
    fs,
    net::Ipv4Addr,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Heard = Arc<Mutex<Vec<Ask>>>;

/// Answers questions in this order, and says nothing more after that. Also what was asked.
fn answers(all: &[&str]) -> (Option<Asker>, Heard) {
    let (heard, mut left) = (Heard::default(), all.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    left.reverse();
    let (keep, left) = (heard.clone(), Mutex::new(left));
    let ask = Asker(Arc::new(move |q| {
        keep.lock().unwrap().push(q);
        let answer = left.lock().unwrap().pop();
        Box::pin(async move { answer })
    }));
    (Some(ask), heard)
}

fn words(heard: &Heard) -> Vec<String> {
    heard.lock().unwrap().iter().map(|a| a.words.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_logs_out() {
    let sshd = Sshd::new().await;
    let link = sshd.link().await;
    assert!(!sshd.sessions().is_empty());
    link.stop();
    until("the server sees it", || sshd.sessions().is_empty()).await;
    assert_eq!(link.open("localhost", 1).await.err().map(|f| f.kind), Some(Kind::Down));
    tokio::time::sleep(Duration::from_millis(600)).await; // it must not come back
    assert!(sshd.sessions().is_empty());
    drop(sshd.link().await);
    until("dropping it is enough", || sshd.sessions().is_empty()).await;
}

/// No program of its own is left behind, so even an app that is killed by force is logged out.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_killed_by_force_is_logged_out() {
    let sshd = Sshd::new().await;
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", "killed", "--ignored", "--nocapture"]).env("KILLED_ARGS", sshd.args().join(" "));
    let out = tokio::task::spawn_blocking(move || child.output().unwrap()).await.unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stdout).contains("logged in"));
    until("the server sees it", || sshd.sessions().is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "started by the test above"]
async fn killed() {
    let Ok(args) = std::env::var("KILLED_ARGS") else { return };
    let options = Options { args: args.split(' ').map(String::from).collect(), batch: true, ..Options::default() };
    let link = SshLink::new("direct", options).unwrap();
    link.connect().await.unwrap();
    println!("\nlogged in");
    signal(std::process::id() as i32, "-KILL");
    tokio::time::sleep(Duration::from_secs(5)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_key_is_opened_only_when_the_server_takes_it() {
    let sshd = Sshd::with("", "open sesame").await;
    // Without anyone to ask, it fails.
    let link = SshLink::new("direct", sshd.options()).unwrap();
    let why = soon(link.connect()).await.unwrap_err().words;
    assert!(why.contains("Permission denied (publickey)"), "{why}");
    let (ask, heard) = answers(&["wrong", "open sesame"]);
    let link = SshLink::new("direct", Options { ask, batch: false, ..sshd.options() }).unwrap();
    soon(link.connect()).await.unwrap();
    let key = sshd.dir.path().join("user").display().to_string();
    assert_eq!(words(&heard), vec![format!("Enter passphrase for key '{key}': "); 2]);
    // A server that does not know the key never makes the person type.
    fs::write(sshd.dir.path().join("authorized_keys"), fs::read(sshd.dir.path().join("host.pub")).unwrap()).unwrap();
    let (ask, heard) = answers(&["open sesame"]);
    let link = SshLink::new("direct", Options { ask, batch: false, ..sshd.options() }).unwrap();
    assert!(soon(link.connect()).await.unwrap_err().words.contains("Permission denied"));
    assert!(words(&heard).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_server_is_asked_about_once() {
    let sshd = Sshd::new().await;
    let known = sshd.dir.path().join("known_hosts");
    fs::remove_file(&known).unwrap();
    let args = |strict: &str| [vec!["-o".into(), format!("StrictHostKeyChecking={strict}")], sshd.args()].concat();
    let connect = async |strict: &str, says: &[&str]| {
        let (ask, heard) = answers(says);
        let link = SshLink::new("direct", Options { args: args(strict), ask, ..Options::default() }).unwrap();
        (soon(link.connect()).await, heard)
    };
    // No, nothing at all, and a server that has to be known already.
    for (strict, says, asked) in [("ask", &["no"][..], 1), ("ask", &[], 1), ("yes", &["yes"], 0)] {
        let (done, heard) = connect(strict, says).await;
        assert!(done.unwrap_err().words.contains("Host key verification failed"));
        assert!(words(&heard).len() == asked && !known.exists());
    }
    let print = Command::new("ssh-keygen").arg("-lf").arg(sshd.dir.path().join("host.pub")).output().unwrap();
    let print = String::from_utf8_lossy(&print.stdout).split(' ').nth(1).unwrap().to_string();
    let (done, heard) = connect("ask", &["yes"]).await;
    done.unwrap();
    let asked = heard.lock().unwrap()[0].clone();
    let start = format!("The authenticity of host '[127.0.0.1]:{} (127.0.0.1)' can't be established.\nED25519 key fingerprint is {print}.\n", sshd.port);
    assert!(asked.confirm && asked.words.starts_with(&start) && asked.words.contains("(yes/no"), "{}", asked.words);
    // ssh itself knows it now too.
    let ssh = Command::new("ssh").args(sshd.args()).args(["-o", "BatchMode=yes", "direct", "echo fine"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ssh.stdout).trim(), "fine");
    let (done, heard) = connect("ask", &[]).await;
    done.unwrap();
    assert!(words(&heard).is_empty());
    // Another key is never taken, whatever the person or the config says.
    let other = fs::read_to_string(sshd.dir.path().join("user.pub")).unwrap();
    fs::write(&known, format!("[127.0.0.1]:{} {other}", sshd.port)).unwrap();
    for strict in ["ask", "no", "accept-new"] {
        let (done, heard) = connect(strict, &["yes"]).await;
        let why = done.unwrap_err().words;
        assert!(why.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") && why.ends_with("Host key verification failed.") && words(&heard).is_empty(), "{why}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_opens_on_the_same_login() {
    // The server runs this instead of the person's own shell, which would write to their history.
    let sshd =
        Sshd::with("ForceCommand if [ -t 0 ]; then stty size; read -r x; stty size; echo \"<$x> $TERM\"; exit 7; else sh -c \"$SSH_ORIGINAL_COMMAND\"; fi", "")
            .await;
    let link = sshd.link().await;
    let terminal = soon(link.terminal((90, 30))).await.unwrap();
    let (resize, mut session) = (terminal.resizer(), terminal.0);
    let mut got = [0; 7];
    soon(session.channel.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"30 90\r\n");
    resize(100, 40);
    tokio::time::sleep(Duration::from_millis(200)).await;
    session.channel.write_all(b"hello\r").await.unwrap();
    let mut rest = String::new();
    soon(session.channel.read_to_string(&mut rest)).await.unwrap();
    assert!(rest.contains("40 100") && rest.contains("<hello> xterm-256color"), "{rest}");
    assert_eq!(soon(session.ended).await, Some(7));
    assert_eq!(sshd.log().matches("Accepted publickey").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_signs_with_its_keys() {
    let sshd = Sshd::new().await;
    let at = |n: &str| sshd.dir.path().join(n);
    let mut agent = Command::new("ssh-agent").args(["-D", "-a"]).arg(at("agent")).stdout(std::process::Stdio::null()).spawn().unwrap();
    until("the agent listens", || at("agent").exists()).await;
    let add = Command::new("ssh-add").arg(at("user")).env("SSH_AUTH_SOCK", at("agent")).stderr(std::process::Stdio::null()).status().unwrap();
    assert!(add.success());
    // Only the public half is on the disk now, as when the key is on a chip.
    fs::remove_file(at("user")).unwrap();
    let args = [vec!["-o".into(), format!("IdentityAgent={}", at("agent").display()), "-o".into(), "IdentitiesOnly=no".into()], sshd.args()].concat();
    let link = SshLink::new("direct", Options { args, batch: true, ..Options::default() }).unwrap();
    let done = soon(link.connect()).await;
    let _ = agent.kill();
    let _ = agent.wait();
    done.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn other_kinds_of_keys_work() {
    for (kind, bits) in [("rsa", "3072"), ("ecdsa", "256")] {
        let sshd = Sshd::new().await;
        for name in ["user", "host"] {
            let file = sshd.dir.path().join(name);
            fs::remove_file(&file).unwrap();
            assert!(Command::new("ssh-keygen").args(["-q", "-t", kind, "-b", bits, "-N", "", "-f"]).arg(&file).status().unwrap().success());
        }
        fs::copy(sshd.dir.path().join("user.pub"), sshd.dir.path().join("authorized_keys")).unwrap();
        let mut sshd = sshd;
        sshd.stop();
        sshd.run().await;
        let public = fs::read_to_string(sshd.dir.path().join("host.pub")).unwrap();
        fs::write(sshd.dir.path().join("known_hosts"), format!("[127.0.0.1]:{} {public}", sshd.port)).unwrap();
        assert_eq!(soon(sshd.link().await.run("echo $((6*7))", None, MOST)).await.unwrap().out, b"42\n", "{kind}");
    }
}

/// A pretend server, because a real one would want the password of a real account.
#[derive(Clone)]
struct Pretend {
    way: &'static str,
    step: u32,
}

impl server::Server for Pretend {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

fn no(more: &[MethodKind], partial_success: bool) -> Result<Auth, russh::Error> {
    Ok(Auth::Reject { proceed_with_methods: Some(MethodSet::from(more)), partial_success })
}

impl server::Handler for Pretend {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        match (self.way, user == "ann" && password == "right") {
            ("password", true) => Ok(Auth::Accept),
            ("both", true) => no(&[MethodKind::KeyboardInteractive], true),
            _ => no(&[MethodKind::Password], false),
        }
    }

    async fn auth_keyboard_interactive<'a>(&'a mut self, _: &str, _: &str, response: Option<Response<'a>>) -> Result<Auth, Self::Error> {
        let given: Vec<String> = response.into_iter().flatten().map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        self.step += 1;
        match given.first().map(String::as_str) {
            None => Ok(Auth::Partial { name: "Two steps".into(), instructions: "Look at your phone.".into(), prompts: vec![("Code: ".into(), true)].into() }),
            Some("123456") => Ok(Auth::Accept),
            Some(_) => no(&[MethodKind::KeyboardInteractive], false),
        }
    }

    async fn channel_open_session(&mut self, channel: russh::Channel<Msg>, reply: server::ChannelOpenHandle, _: &mut Session) -> Result<(), Self::Error> {
        reply.accept().await;
        drop(channel);
        Ok(())
    }

    async fn exec_request(&mut self, channel: russh::ChannelId, _: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.exit_status_request(channel, 0)?;
        session.close(channel)
    }
}

/// Logs in to a pretend server, and gives what was asked.
async fn pretend(way: &'static str, first: &[MethodKind], says: &[&str]) -> (Result<(), Fault>, Vec<String>) {
    let (dir, port) = (Temporary::new(), free_port());
    let key = dir.path().join("host");
    assert!(Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&key).status().unwrap().success());
    let key: PrivateKey = russh::keys::load_secret_key(&key, None).unwrap();
    assert_eq!(key.algorithm(), Algorithm::Ed25519);
    let public: PublicKey = key.public_key().clone();
    fs::write(dir.path().join("known"), format!("[127.0.0.1]:{port} {}", public.to_openssh().unwrap())).unwrap();
    let mut config = server::Config::default();
    (config.keys, config.methods, config.auth_rejection_time) = (vec![key], MethodSet::from(first), Duration::from_millis(1));
    let task = tokio::spawn(async move { Pretend { way, step: 0 }.run_on_address(Arc::new(config), (Ipv4Addr::LOCALHOST, port)).await });
    until("it listens", || std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok()).await;
    let (ask, heard) = answers(says);
    let known = dir.path().join("known").display().to_string();
    let args =
        ["-F", "none", "-o", "IdentityAgent=none", "-o", &format!("UserKnownHostsFile={known}"), "-o", "IdentityFile=/nowhere"].map(String::from).to_vec();
    let link = SshLink::new(&format!("ssh://ann@127.0.0.1:{port}"), Options { args, ask, ..Options::default() }).unwrap();
    let done = soon(link.connect()).await;
    drop(link);
    task.abort();
    (done, words(&heard))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_and_a_code_are_asked_for() {
    let password = "ann@127.0.0.1's password: ".to_string();
    let code = "Two steps\nLook at your phone.\n(ann@127.0.0.1) Code: ".to_string();
    let (done, asked) = pretend("password", &[MethodKind::Password], &["wrong", "right"]).await;
    assert_eq!((done, asked), (Ok(()), vec![password.clone(); 2]));
    let (done, asked) = pretend("password", &[MethodKind::Password], &["a", "b", "c", "right"]).await;
    assert!(done.unwrap_err().words.contains("Permission denied (password)") && asked.len() == 3);
    // Going away without an answer ends it at once.
    let (done, asked) = pretend("password", &[MethodKind::Password], &[]).await;
    assert!(done.unwrap_err().words.contains("Permission denied") && asked.len() == 1);
    let (done, asked) = pretend("code", &[MethodKind::KeyboardInteractive], &["000000", "123456"]).await;
    assert_eq!((done, asked), (Ok(()), vec![code.clone(); 2]));
    let (done, asked) = pretend("both", &[MethodKind::Password], &["right", "123456"]).await;
    assert_eq!((done, asked), (Ok(()), vec![password, code]));
}
