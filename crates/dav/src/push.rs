//! Nextcloud `notify_push` listener: a websocket that says when files changed, so sync need not poll.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use rustls_platform_verifier::BuilderVerifierExt;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::Message;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushEvent {
    /// Authentication succeeded; events follow.
    Ready,
    /// Something in the user's files changed.
    File,
}

/// Connects, authenticates with `user` and `password` (the app password), and calls `on_event` until the
/// connection ends. Returns `Ok` on a clean close; the caller reconnects with backoff either way.
pub async fn listen(ws_url: &str, user: &str, password: &str, mut on_event: impl FnMut(PushEvent)) -> Result<()> {
    // Same verifier as reqwest, with an explicit provider so no process-wide default must be installed.
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .and_then(|b| b.with_platform_verifier())
        .map_err(|e| Error::Push(e.to_string()))?
        .with_no_client_auth();
    let (mut ws, _) =
        tokio_tungstenite::connect_async_tls_with_config(ws_url, None, false, Some(Connector::Rustls(Arc::new(tls))))
            .await
            .map_err(|e| Error::Push(e.to_string()))?;
    ws.send(Message::text(user)).await.map_err(|e| Error::Push(e.to_string()))?;
    ws.send(Message::text(password)).await.map_err(|e| Error::Push(e.to_string()))?;
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|e| Error::Push(e.to_string()))?;
        let Message::Text(text) = msg else { continue };
        match parse(&text) {
            Some(Ok(ev)) => on_event(ev),
            Some(Err(())) => return Err(Error::Unauthorized),
            None => {}
        }
    }
    Ok(())
}

/// `Some(Err)` for a rejected login; `None` for messages sync does not use (activities, notifications).
fn parse(msg: &str) -> Option<std::result::Result<PushEvent, ()>> {
    let msg = msg.trim();
    if msg == "authenticated" {
        Some(Ok(PushEvent::Ready))
    } else if msg == "notify_file" || msg.starts_with("notify_file_id") {
        Some(Ok(PushEvent::File))
    } else if msg.starts_with("err:") {
        Some(Err(()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_messages() {
        assert_eq!(parse("authenticated"), Some(Ok(PushEvent::Ready)));
        assert_eq!(parse("notify_file"), Some(Ok(PushEvent::File)));
        assert_eq!(parse("notify_file_id [12]"), Some(Ok(PushEvent::File)));
        assert_eq!(parse("err: Invalid credentials"), Some(Err(())));
        assert_eq!(parse("notify_activity"), None);
    }
}
