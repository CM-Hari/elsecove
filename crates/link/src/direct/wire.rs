//! What carries a login: a connection that can be cut, and that tells when it is gone.
use super::settings::Settings;
use crate::program::{Program, shell};
use base::machine::{Later, Wire};
use std::{
    io,
    pin::Pin,
    process::Stdio,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::watch,
};

pub struct Tap {
    wire: Box<dyn Wire>,
    /// Resolves when somebody wants the connection to end. Nothing after that.
    cut: Option<Later<'static, ()>>,
    gone: watch::Sender<bool>,
}

impl Tap {
    /// The connection, what cuts it, and what tells that it is gone.
    pub fn new(wire: Box<dyn Wire>) -> (Self, watch::Sender<bool>, watch::Receiver<bool>) {
        let ((cut, mut wanted), (gone, told)) = (watch::channel(false), watch::channel(false));
        let wait = Box::pin(async move {
            let _ = wanted.wait_for(|w| *w).await;
        });
        (Self { wire, cut: Some(wait), gone }, cut, told)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.gone.send_replace(true);
    }
}

impl AsyncRead for Tap {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.cut.as_mut().is_none_or(|c| c.as_mut().poll(cx).is_ready()) {
            self.cut = None;
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        Pin::new(&mut self.wire).poll_read(cx, buf)
    }
}

impl AsyncWrite for Tap {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        // A server that takes nothing must not keep the connection from being cut.
        if self.cut.as_mut().is_none_or(|c| c.as_mut().poll(cx).is_ready()) {
            self.cut = None;
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        Pin::new(&mut self.wire).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.wire).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.wire).poll_shutdown(cx)
    }
}

/// A connection together with what it depends on, such as the login it goes through.
pub struct Held<W, T> {
    pub wire: W,
    pub _way: T,
}

impl<W: Unpin, T> Held<W, T> {
    fn wire(self: Pin<&mut Self>) -> Pin<&mut W>
    where
        T: Unpin,
    {
        Pin::new(&mut self.get_mut().wire)
    }
}

impl<W: AsyncRead + Unpin, T: Unpin> AsyncRead for Held<W, T> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        self.wire().poll_read(cx, buf)
    }
}

impl<W: AsyncWrite + Unpin, T: Unpin> AsyncWrite for Held<W, T> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        self.wire().poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.wire().poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.wire().poll_shutdown(cx)
    }
}

/// Fills in the words that ssh fills in. A name with anything in it that a shell could understand as more than a name is refused.
fn filled(command: &str, s: &Settings, asked: &str) -> Result<String, String> {
    let good = |w: &str| !w.starts_with('-') && w.chars().all(|c| c.is_alphanumeric() || "._:@+-[]/".contains(c));
    let mut out = String::new();
    let mut rest = command.chars();
    while let Some(c) = rest.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let word = match rest.next() {
            Some('%') => "%".to_string(),
            Some('h') => s.host.clone(),
            Some('p') => s.port.to_string(),
            Some('r') => s.user.clone(),
            Some('n') => asked.to_string(),
            other => return Err(format!("its ProxyCommand uses %{}, which is not supported here", other.map(String::from).unwrap_or_default())),
        };
        if word != "%" && !good(&word) {
            return Err("a name in its ProxyCommand has unusual characters".into());
        }
        out.push_str(&word);
    }
    Ok(out)
}

/// The program from a ProxyCommand line as a connection.
pub fn command(command: &str, s: &Settings, asked: &str) -> Result<Box<dyn Wire>, String> {
    let broken = |e: io::Error| format!("its ProxyCommand did not start ({e})");
    let line = filled(command, s, asked)?;
    let mut program = Program::start(shell(&line).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()), true).map_err(broken)?;
    match program.child().map(|c| (c.stdin.take(), c.stdout.take())) {
        Some((Some(stdin), Some(stdout))) => Ok(Box::new(Held { wire: tokio::io::join(stdout, stdin), _way: program })),
        _ => Err(broken(io::ErrorKind::BrokenPipe.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_command_gets_plain_names_only() {
        let s = |host: &str| Settings { host: host.into(), port: 2222, user: "ann".into(), ..Settings::default() };
        assert_eq!(filled("nc %h %p # %r %n 100%%", &s("10.0.0.4"), "shop").unwrap(), "nc 10.0.0.4 2222 # ann shop 100%");
        for bad in ["a;reboot", "$(id)", "-oX", "a b", "a&b", "a|b", "a\"b", "%PATH%"] {
            assert!(filled("nc %h", &s(bad), "shop").is_err(), "{bad}");
        }
        assert!(filled("x %C", &s("a"), "shop").is_err());
    }
}
