//! Work that waits, on another thread, reaches the app and its pages through here.
use crate::app::{App, with};
use engine::on_main;
use serde_json::Value;
use std::{cell::Cell, time::Duration};
use tokio::{sync::oneshot, time::timeout};

/// Does something with the app on the main thread, and brings back what came of it.
pub async fn on<T: Send + 'static>(f: impl FnOnce(&mut App) -> T + Send + 'static) -> Result<T, String> {
    let (tell, told) = oneshot::channel();
    on_main(move |_| {
        if let Some(t) = with(f) {
            let _ = tell.send(t);
        }
    });
    told.await.map_err(|_| "The browser was busy with something else. Try again.".into())
}

pub async fn with_view(id: u32, f: impl FnOnce(&engine::View) + Send + 'static) -> Result<(), String> {
    on(move |a| a.acting(id).and_then(|t| t.view).map(f)).await?.ok_or_else(|| "The tab was closed.".into())
}

/// Runs the body of an async function in a page, in our own world or in the page's, and gives the value of the JSON it returns.
pub async fn script(id: u32, own: bool, body: String, wait: Duration) -> Result<Value, String> {
    let (tell, told) = oneshot::channel();
    let tell = Cell::new(Some(tell));
    with_view(id, move |v| {
        v.run(own, &body, move |r| {
            if let Some(tell) = tell.take() {
                let _ = tell.send(r);
            }
        });
    })
    .await?;
    let answer = timeout(wait, told).await.ok().and_then(Result::ok).and_then(Result::ok);
    answer.and_then(|a| serde_json::from_str(&a).ok()).ok_or_else(|| "The page is busy and did not answer.".into())
}

/// A JPEG of a page or a part of it.
pub async fn picture(id: u32, part: Option<engine::Place>, most: f64, quality: f64) -> Option<Vec<u8>> {
    let (tell, got) = oneshot::channel();
    let tell = Cell::new(Some(tell));
    with_view(id, move |v| {
        v.jpeg(part, most, quality, move |jpeg| {
            if let Some(tell) = tell.take() {
                let _ = tell.send(jpeg);
            }
        });
    })
    .await
    .ok()?;
    timeout(Duration::from_secs(10), got).await.ok()?.ok()?
}
