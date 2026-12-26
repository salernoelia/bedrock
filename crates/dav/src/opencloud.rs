//! OpenCloud's server-sent events: the stream its web UI uses to learn that files changed, so sync
//! need not poll. Same role as Nextcloud's `notify_push` ([`crate::push`]).

use std::time::Duration;

use crate::{Client, Error, Result};

const SSE_PATH: &str = "ocs/v2.php/apps/notifications/api/v1/notifications/sse";

/// With no bytes for this long the connection counts as dead and [`listen`] returns, so the caller
/// reconnects instead of waiting on a socket that silently went away.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// Event types that mean file contents or the tree changed. `postprocessing-finished` is when an
/// upload from another device becomes downloadable; before that the server answers 425.
const FILE_EVENTS: &[&str] = &[
    "postprocessing-finished",
    "file-touched",
    "folder-created",
    "item-trashed",
    "item-restored",
    "item-moved",
    "item-renamed",
];

/// Reads the stream, calling `on_change` for each file event, until it ends or goes idle. Returns
/// `Ok` then; the caller reconnects with backoff either way, and stops on [`Error::Unauthorized`].
pub async fn listen(client: &Client, mut on_change: impl FnMut()) -> Result<()> {
    let mut res =
        client.open_stream(SSE_PATH, &[("Accept", "text/event-stream"), ("Cache-Control", "no-cache")]).await?;
    let mut parser = Parser::default();
    loop {
        let chunk = match tokio::time::timeout(IDLE, res.chunk()).await {
            Err(_) | Ok(Ok(None)) => return Ok(()),
            Ok(Err(e)) => return Err(Error::Http(e)),
            Ok(Ok(Some(c))) => c,
        };
        for event in parser.feed(&chunk) {
            if FILE_EVENTS.contains(&event.as_str()) {
                on_change();
            }
        }
    }
}

/// Splits a `text/event-stream` body into event names. Payloads are not needed: any file event
/// triggers a sync pass, which finds what changed through ETags.
#[derive(Default)]
struct Parser {
    line: Vec<u8>,
    event: Option<String>,
}

impl Parser {
    fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        for &b in bytes {
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(&line)).into_owned();
            if line.is_empty() {
                // A blank line ends the event. Without an `event:` field the type is "message".
                if let Some(e) = self.event.take() {
                    out.push(e);
                }
            } else if let Some(name) = line.strip_prefix("event:") {
                self.event = Some(name.trim().to_owned());
            }
            // `data:`, `id:`, `retry:` and `:` comments (keepalives) carry nothing sync needs.
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_chunks() {
        let mut p = Parser::default();
        assert!(p.feed(b": keepalive\n\nevent: postprocess").is_empty());
        assert_eq!(p.feed(b"ing-finished\r\ndata: {\"itemid\":\"x\"}\r\n\r\n"), vec!["postprocessing-finished"]);
        assert_eq!(
            p.feed(b"event: item-moved\ndata: {}\n\nevent: share-created\ndata: {}\n\ndata: no type\n\n"),
            vec!["item-moved", "share-created"]
        );
        assert!(FILE_EVENTS.contains(&"item-moved") && !FILE_EVENTS.contains(&"share-created"));
    }

    /// One connection to a local server that checks the path and credentials, then streams events.
    #[tokio::test]
    async fn listen_reports_file_events_until_the_stream_ends() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let serve = tokio::spawn(async move {
            let (mut sock, _) = server.accept().await.unwrap();
            let mut req = vec![0; 4096];
            let n = sock.read(&mut req).await.unwrap();
            let req = String::from_utf8_lossy(&req[..n]).into_owned();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            sock.write_all(head.as_bytes()).await.unwrap();
            for part in ["event: file-touched\ndata: {}\n\n", ": keepalive\n\n", "event: share-created\ndata: {}\n\n"] {
                sock.write_all(part.as_bytes()).await.unwrap();
                sock.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            sock.write_all(b"event: item-moved\ndata: {}\n\n").await.unwrap();
            req
        });
        let client = Client::new(&base, "me", "token").unwrap();
        let mut changes = 0;
        listen(&client, || changes += 1).await.unwrap();
        let req = serve.await.unwrap();
        assert!(req.starts_with(&format!("GET /{SSE_PATH} ")), "{req}");
        assert!(req.to_lowercase().contains("authorization: basic bwu6dg9rzw4="), "{req}");
        assert_eq!(changes, 2);
    }
}
