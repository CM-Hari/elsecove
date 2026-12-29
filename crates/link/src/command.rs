//! Running one command on a login and taking what it prints.
use crate::login::{Mux, Session};
use base::machine::{Fault, Output};
use std::pin::pin;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

/// Runs one command and waits for it. Once it has printed more than `most` it is stopped, so a command gone wild cannot fill memory.
pub async fn run(mux: &Mux, command: &str, input: Option<&[u8]>, most: usize) -> Result<Output, Fault> {
    let Session { channel, ended } = mux.exec(command).await?;
    let (mut from, mut to) = tokio::io::split(channel);
    let mut out = Vec::new();
    let whole = {
        let feed = async {
            let _ = to.write_all(input.unwrap_or_default()).await;
            let _ = to.shutdown().await;
        };
        both(feed, gather(&mut from, most, &mut out)).await
    };
    let channel = from.unsplit(to);
    let errors = channel.errors();
    if !whole {
        return Ok(Output { code: None, out, errors });
    }
    let code = ended.await;
    let errors = [errors, channel.errors()].concat();
    Ok(Output { code, out, errors })
}

/// Feeds a command while its output is read, and stops feeding it once that has ended.
pub async fn both<T>(feed: impl Future<Output = ()>, read: impl Future<Output = T>) -> T {
    let (mut feed, mut read) = (pin!(feed), pin!(read));
    let mut fed = false;
    loop {
        tokio::select! {
            done = &mut read => return done,
            () = &mut feed, if !fed => fed = true,
        }
    }
}

/// Reads up to `most` bytes into `out`. False means that there was more, or that the connection went away.
pub async fn gather(from: &mut (impl AsyncRead + Unpin), most: usize, out: &mut Vec<u8>) -> bool {
    loop {
        out.reserve(16384); // or it would read in very small steps
        match from.read_buf(out).await {
            Ok(0) => return true,
            Ok(_) if out.len() <= most => {}
            Ok(_) => {
                out.truncate(most);
                return false;
            }
            Err(_) => return false,
        }
    }
}
