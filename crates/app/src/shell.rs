//! One shell, on this computer or on a server over the login that the app already has. The terminal uses it, and an add-on can.
use crate::screens;
use link::SshLink;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    ffi::OsString,
    io::{Read, Write},
    path::Path,
    sync::{Arc, Condvar, Mutex, mpsc::channel},
    thread,
    time::Duration,
};

/// How far the page may be behind before the program has to wait, and when it may go on. Counted as JavaScript does: in UTF-16 units.
const HIGH: usize = 400_000;
const LOW: usize = 80_000;
/// Holds a program back that prints faster than the page can draw.
#[derive(Default)]
struct Brake {
    behind: Mutex<usize>,
    freed: Condvar,
}

impl Brake {
    fn sent(&self, n: usize) {
        let mut behind = self.behind.lock().unwrap_or_else(|e| e.into_inner());
        *behind += n;
        if *behind > HIGH {
            while *behind >= LOW {
                behind = self.freed.wait(behind).unwrap_or_else(|e| e.into_inner());
            }
        }
    }

    fn seen(&self, n: usize) {
        let mut behind = self.behind.lock().unwrap_or_else(|e| e.into_inner());
        *behind = behind.saturating_sub(n);
        if *behind < LOW {
            self.freed.notify_all();
        }
    }
}

/// Your environment, without what belongs to this app.
fn environment() -> Vec<(OsString, OsString)> {
    let own = format!("{}_", env!("PRODUCT_ID").to_uppercase());
    let mut all: Vec<_> = std::env::vars_os()
        .filter(|(k, _)| {
            let k = k.to_string_lossy().to_uppercase();
            !k.starts_with(&own) && !k.starts_with("ASKPASS_") && !k.starts_with("SSH_ASKPASS")
        })
        .collect();
    if std::env::var_os("LANG").is_none_or(|l| l.is_empty()) {
        all.push(("LANG".into(), "en_US.UTF-8".into()));
    }
    all.extend([("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", screens::NAME)].map(|(k, v)| (k.into(), v.into())));
    all
}

/// The newer PowerShell if you have it, or the one that every Windows has.
#[cfg(windows)]
fn own_shell() -> String {
    let there = std::env::var_os("PATH").is_some_and(|all| std::env::split_paths(&all).any(|p| p.join("pwsh.exe").is_file()));
    if there { "pwsh.exe" } else { "powershell.exe" }.into()
}

#[cfg(unix)]
fn own_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| if Path::new("/bin/zsh").exists() { "/bin/zsh" } else { "/bin/sh" }.into())
}

/// The part of the bytes that is whole text. A character that is cut off at the end stays behind for the next piece.
fn whole(bytes: &mut Vec<u8>) -> String {
    let mut out = String::new();
    loop {
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                out.push_str(text);
                bytes.clear();
                return out;
            }
            Err(e) => {
                let good = e.valid_up_to();
                out.push_str(&String::from_utf8_lossy(&bytes[..good]));
                match e.error_len() {
                    Some(bad) => {
                        out.push('\u{fffd}');
                        bytes.drain(..good + bad);
                    }
                    None => {
                        bytes.drain(..good);
                        return out;
                    }
                }
            }
        }
    }
}

/// What a shell tells, from a thread of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Text(String),
    /// The last thing it says. `cut` means that something stopped it.
    End {
        code: u32,
        cut: bool,
    },
}

/// Dropping it ends the shell.
pub struct Shell {
    /// The program, such as `ssh` or `zsh`.
    pub name: String,
    brake: Arc<Brake>,
    typed: Box<dyn Fn(Vec<u8>) + Send>,
    size: Box<dyn Fn(u16, u16) + Send>,
    stop: Box<dyn FnMut() + Send>,
}

impl Shell {
    /// Columns come first in `size`. Tell it with `seen` how much of the text was drawn, or it stops after a while and waits for that.
    pub(crate) fn start(link: Option<&Arc<SshLink>>, size: (u16, u16), tell: impl Fn(Said) + Send + Sync + 'static) -> Result<Self, String> {
        #[cfg(windows)]
        if let Some(link) = link {
            return Ok(Self::away(link.clone(), size, tell));
        }
        let words = |e: &dyn std::fmt::Display| e.to_string();
        let pair = native_pty_system().openpty(PtySize { rows: size.1, cols: size.0, pixel_width: 0, pixel_height: 0 }).map_err(|e| words(&e))?;
        let program = if link.is_some() { "ssh".into() } else { own_shell() };
        let mut command = CommandBuilder::new(&program);
        #[cfg(unix)]
        match link {
            Some(link) => command.args(link.shell_args()),
            None => command.arg("-l"),
        }
        #[cfg(windows)]
        command.arg("-NoLogo");
        command.env_clear();
        environment().into_iter().for_each(|(k, v)| command.env(k, v));
        if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            command.cwd(home);
        }
        let mut child = pair.slave.spawn_command(command).map_err(|e| words(&e))?;
        drop(pair.slave);
        let mut killer = child.clone_killer();
        let (mut reader, mut writer) = (pair.master.try_clone_reader().map_err(|e| words(&e))?, pair.master.take_writer().map_err(|e| words(&e))?);
        let (brake, tell) = (Arc::new(Brake::default()), Arc::new(tell));
        let (typed, keys) = channel::<Vec<u8>>();
        // Typing goes through a thread of its own, because a program that does not read makes the writer wait.
        thread::spawn(move || {
            for bytes in keys {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    return;
                }
            }
        });
        let (done, all_read) = channel::<()>();
        let (say, hold) = (tell.clone(), brake.clone());
        thread::spawn(move || {
            let (mut piece, mut rest) = (vec![0; 65536], Vec::new());
            while let Ok(n @ 1..) = reader.read(&mut piece) {
                rest.extend_from_slice(&piece[..n]);
                let text = whole(&mut rest);
                if text.is_empty() {
                    continue;
                }
                let long = text.encode_utf16().count();
                say(Said::Text(text));
                hold.sent(long);
            }
            drop(done);
        });
        thread::spawn(move || {
            let status = child.wait();
            // Its last words come first. A program it left running can hold the line open, so this does not wait for long.
            let _ = all_read.recv_timeout(Duration::from_millis(300));
            let (code, cut) = status.map_or((1, false), |s| (s.exit_code(), s.signal().is_some()));
            tell(Said::End { code, cut });
        });
        let name = Path::new(&program).file_name().map_or_else(|| "sh".into(), |n| n.to_string_lossy().into_owned());
        let screen = pair.master;
        Ok(Self {
            name,
            brake,
            typed: Box::new(move |bytes| _ = typed.send(bytes)),
            size: Box::new(move |cols, rows| _ = screen.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })),
            stop: Box::new(move || _ = killer.kill()),
        })
    }

    /// One on a server, where the app is logged in by itself and no program stands between the two.
    #[cfg(windows)]
    fn away(link: Arc<SshLink>, size: (u16, u16), tell: impl Fn(Said) + Send + Sync + 'static) -> Self {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt, split},
            sync::{mpsc, watch},
        };
        let (brake, (typed, mut keys)) = (Arc::new(Brake::default()), mpsc::unbounded_channel::<Vec<u8>>());
        let (stop, mut stopped) = watch::channel(false);
        let (sizes, mut wanted) = watch::channel(size);
        let hold = brake.clone();
        let work = async move {
            let there = tokio::select! {
                there = link.terminal(size) => there,
                _ = stopped.changed() => return (0, true),
            };
            let there = match there {
                Ok(there) => there,
                Err(e) => {
                    tell(Said::Text(format!("{}\r\n", e.words)));
                    tell(Said::End { code: 255, cut: false });
                    return (255, false);
                }
            };
            let resize = there.resizer();
            let ended = there.0.ended;
            let (mut read, mut write) = split(there.0.channel);
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        bytes = keys.recv() => match bytes {
                            Some(bytes) if write.write_all(&bytes).await.is_ok() => {}
                            _ => return,
                        },
                        Ok(()) = wanted.changed() => {
                            let (cols, rows) = *wanted.borrow_and_update();
                            resize(cols, rows);
                        }
                    }
                }
            });
            let (mut piece, mut rest) = (vec![0; 65536], Vec::new());
            loop {
                let got = tokio::select! {
                    got = read.read(&mut piece) => got,
                    _ = stopped.changed() => break,
                };
                let Ok(n @ 1..) = got else { break };
                rest.extend_from_slice(&piece[..n]);
                let text = whole(&mut rest);
                if !text.is_empty() {
                    let long = text.encode_utf16().count();
                    tell(Said::Text(text));
                    hold.sent(long);
                }
            }
            drop(read);
            // A connection that went away has no result. The page then says that it was cut off.
            let code = tokio::time::timeout(Duration::from_secs(3), ended).await.ok().flatten();
            tell(Said::End { code: code.unwrap_or(255), cut: code.is_none() });
            (0, false)
        };
        // It may have to wait for the page, so it gets a thread of its own.
        thread::spawn(move || _ = crate::server::WORK.handle().block_on(work));
        Self {
            name: "ssh".into(),
            brake,
            typed: Box::new(move |bytes| _ = typed.send(bytes)),
            size: Box::new(move |cols, rows| _ = sizes.send((cols, rows))),
            stop: Box::new(move || _ = stop.send(true)),
        }
    }

    pub fn type_in(&self, text: &str) {
        (self.typed)(text.as_bytes().to_vec());
    }

    /// So much of its text was drawn, counted in UTF-16 units as JavaScript does.
    pub fn seen(&self, n: usize) {
        self.brake.seen(n);
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        (self.size)(cols, rows);
    }

    pub fn end(&mut self) {
        (self.stop)();
        self.brake.seen(usize::MAX);
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_character_that_is_cut_in_two() {
        let euro = "a€b".as_bytes();
        let mut rest = euro[..2].to_vec();
        assert_eq!(whole(&mut rest), "a");
        rest.extend_from_slice(&euro[2..]);
        assert_eq!((whole(&mut rest), rest.len()), ("€b".into(), 0));
        let mut bad = vec![b'x', 0xff, b'y', 0xe2, 0x82];
        assert_eq!((whole(&mut bad), bad.len()), ("x\u{fffd}y".into(), 2));
    }

    #[test]
    fn the_brake_holds_and_lets_go() {
        let brake = Arc::new(Brake::default());
        let (b, (tell, heard)) = (brake.clone(), channel());
        thread::spawn(move || {
            b.sent(HIGH);
            tell.send(1).unwrap();
            b.sent(1);
            tell.send(2).unwrap();
        });
        let soon = Duration::from_millis(150);
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok(1));
        assert!(heard.recv_timeout(soon).is_err(), "it has to wait");
        brake.seen(HIGH - LOW);
        assert!(heard.recv_timeout(soon).is_err(), "still too far behind");
        brake.seen(2);
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok(2));
    }

    #[test]
    fn programs_do_not_see_what_is_the_apps_own() {
        let all = environment();
        let has = |k: &str| all.iter().any(|e| e.0.eq_ignore_ascii_case(k));
        assert!(has("PATH") && has("TERM") && has("LANG"));
        assert!(!all.iter().any(|e| e.0.to_string_lossy().starts_with("ELSECOVE_")));
    }
}
