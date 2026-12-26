//! End-to-end runs against a real Nextcloud. Needs BEDROCK_NC_URL, BEDROCK_NC_USER and BEDROCK_NC_PASS:
//! `set -a; source dev/.env.test; set +a; cargo test -p bedrock-sync -- --ignored`.
//! Each test works in its own `bedrock-test-<uuid>` folder and deletes it afterwards.

// Test-only code, including the proxy in `support`: failing loudly is the point.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::fs;
use std::path::Path;
use std::time::Duration;

use bedrock_dav::nextcloud;
use bedrock_dav::push::{self, PushEvent};
use support::{Fault, Remote};

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join("local").join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn read(root: &Path, rel: &str) -> Option<String> {
    fs::read_to_string(root.join("local").join(rel)).ok()
}

fn files(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join("local"), &root.join("local"), &mut out);
    out.sort();
    out
}

macro_rules! remote_or_skip {
    () => {
        match Remote::new().await {
            Some(r) => r,
            None => {
                eprintln!("BEDROCK_NC_* not set; skipping");
                return;
            }
        }
    };
}

#[tokio::test]
#[ignore]
async fn first_sync_both_ways_then_no_change_is_one_request() {
    let remote = remote_or_skip!();
    remote.put("from-remote.md", "remote note\n").await;
    remote.put("deep/er/r.png", "png").await;
    let a = tempfile::tempdir().unwrap();
    write(a.path(), "a.md", "local note\n");
    write(a.path(), "sub/b.md", "b\n");
    write(a.path(), "sub/pic.png", "binary");
    let engine = remote.engine(a.path(), "A");

    let r = engine.run(false).await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!((r.uploaded, r.downloaded), (3, 2));
    assert_eq!(read(a.path(), "from-remote.md").as_deref(), Some("remote note\n"));
    assert_eq!(read(a.path(), "deep/er/r.png").as_deref(), Some("png"));
    assert_eq!(remote.get("sub/b.md").await.as_deref(), Some("b\n"));
    assert_eq!(remote.get("sub/pic.png").await.as_deref(), Some("binary"));

    remote.proxy.reset();
    let r = engine.run(false).await.unwrap();
    assert_eq!(r, bedrock_sync::Report::default());
    assert_eq!(remote.proxy.count(), 1, "a run without changes is one request");
}

#[tokio::test]
#[ignore]
async fn edit_on_a_appears_on_b_and_back() {
    let remote = remote_or_skip!();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ea, eb) = (remote.engine(a.path(), "A"), remote.engine(b.path(), "B"));
    write(a.path(), "n.md", "one\n");
    ea.run(false).await.unwrap();
    let r = eb.run(false).await.unwrap();
    assert_eq!(r.changed_local, ["n.md"]);
    assert_eq!(read(b.path(), "n.md").as_deref(), Some("one\n"));

    // The phone-to-desktop path: a save pushes one file without listing.
    write(b.path(), "n.md", "one\ntwo\n");
    remote.proxy.reset();
    let r = eb.push_one("n.md").await.unwrap();
    assert_eq!(r.uploaded, 1);
    assert_eq!(remote.proxy.count(), 1);
    let r = ea.run(false).await.unwrap();
    assert_eq!(r.downloaded, 1, "{r:?}");
    assert_eq!(read(a.path(), "n.md").as_deref(), Some("one\ntwo\n"));

    // Deleting one of two files trips the 10 % guard; confirming applies it on both sides.
    write(a.path(), "keep.md", "k\n");
    ea.run(false).await.unwrap();
    eb.run(false).await.unwrap();
    fs::remove_file(a.path().join("local/n.md")).unwrap();
    let r = ea.run(true).await.unwrap();
    assert_eq!(r.deleted_remote, 1);
    let r = eb.run(true).await.unwrap();
    assert_eq!(r.deleted_local, 1);
    assert_eq!(files(b.path()), ["keep.md"]);
}

#[tokio::test]
#[ignore]
async fn concurrent_edits_merge_cleanly_or_make_a_conflict_copy() {
    let remote = remote_or_skip!();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ea, eb) = (remote.engine(a.path(), "A"), remote.engine(b.path(), "B"));
    write(a.path(), "n.md", "1\n2\n3\n4\n5\n");
    ea.run(false).await.unwrap();
    eb.run(false).await.unwrap();

    write(a.path(), "n.md", "1 a\n2\n3\n4\n5\n");
    write(b.path(), "n.md", "1\n2\n3\n4\n5 b\n");
    ea.run(false).await.unwrap();
    let r = eb.run(false).await.unwrap();
    assert_eq!(r.merged, 1, "{r:?}");
    assert!(r.conflicts.is_empty());
    ea.run(false).await.unwrap();
    let merged = "1 a\n2\n3\n4\n5 b\n";
    assert_eq!(read(a.path(), "n.md").as_deref(), Some(merged));
    assert_eq!(read(b.path(), "n.md").as_deref(), Some(merged));
    assert_eq!(remote.get("n.md").await.as_deref(), Some(merged));

    write(a.path(), "n.md", "1 A\n2\n3\n4\n5 b\n");
    write(b.path(), "n.md", "1 B\n2\n3\n4\n5 b\n");
    ea.run(false).await.unwrap();
    let r = eb.run(false).await.unwrap();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    let copy = &r.conflicts[0];
    assert!(copy.starts_with("n (conflict B ") && copy.ends_with(").md"), "{copy}");
    assert_eq!(read(b.path(), "n.md").as_deref(), Some("1 A\n2\n3\n4\n5 b\n"));
    assert_eq!(read(b.path(), copy).as_deref(), Some("1 B\n2\n3\n4\n5 b\n"));
    ea.run(false).await.unwrap();
    assert_eq!(files(a.path()), files(b.path()));
    assert_eq!(read(a.path(), copy).as_deref(), Some("1 B\n2\n3\n4\n5 b\n"));

    // Binary files never merge: same content is adopted silently, different content conflicts.
    write(a.path(), "same.png", "x");
    write(b.path(), "same.png", "x");
    ea.run(false).await.unwrap();
    let r = eb.run(false).await.unwrap();
    assert!(r.conflicts.is_empty() && r.errors.is_empty(), "{r:?}");
}

#[tokio::test]
#[ignore]
async fn remote_move_is_a_local_rename_and_local_move_is_a_remote_move() {
    let remote = remote_or_skip!();
    let a = tempfile::tempdir().unwrap();
    let ea = remote.engine(a.path(), "A");
    for i in 0..12 {
        write(a.path(), &format!("f{i}.md"), &format!("{i}\n"));
    }
    write(a.path(), "old/x.png", "some image bytes");
    ea.run(false).await.unwrap();

    remote.direct.mv("old/x.png", "new/place/x.png", None).await.unwrap();
    let r = ea.run(false).await.unwrap();
    assert_eq!((r.moved, r.downloaded, r.deleted_local), (1, 0, 0), "{r:?}");
    assert_eq!(read(a.path(), "new/place/x.png").as_deref(), Some("some image bytes"));
    assert!(!a.path().join("local/old").exists());

    fs::rename(a.path().join("local/f0.md"), a.path().join("local/g0.md")).unwrap();
    remote.proxy.reset();
    let r = ea.run(false).await.unwrap();
    assert_eq!((r.moved, r.uploaded, r.deleted_remote), (1, 0, 0), "{r:?}");
    assert_eq!(remote.get("g0.md").await.as_deref(), Some("0\n"));
    assert_eq!(remote.get("f0.md").await, None);
}

#[tokio::test]
#[ignore]
async fn deletion_guard_waits_for_confirmation() {
    let remote = remote_or_skip!();
    let a = tempfile::tempdir().unwrap();
    let ea = remote.engine(a.path(), "A");
    for i in 0..5 {
        write(a.path(), &format!("f{i}.md"), "x\n");
    }
    ea.run(false).await.unwrap();
    for i in 0..3 {
        remote.direct.delete(&format!("f{i}.md"), None).await.unwrap();
    }
    let r = ea.run(false).await.unwrap();
    let pending = r.needs_confirmation.expect("guard must trip");
    assert_eq!(pending.deletes_local.len(), 3);
    assert_eq!(files(a.path()).len(), 5, "nothing deleted before confirmation");
    let r = ea.run(true).await.unwrap();
    assert_eq!(r.deleted_local, 3);
    assert_eq!(files(a.path()), ["f3.md", "f4.md"]);
}

#[tokio::test]
#[ignore]
async fn precondition_failure_reconciles_the_path_again() {
    let remote = remote_or_skip!();
    let a = tempfile::tempdir().unwrap();
    let ea = remote.engine(a.path(), "A");
    write(a.path(), "n.md", "1\n2\n3\n4\n5\n");
    ea.run(false).await.unwrap();

    write(a.path(), "n.md", "1 local\n2\n3\n4\n5\n");
    // Another device writes between listing and upload, so the conditional PUT gets a real 412.
    remote.proxy.inject("PUT", "/n.md", Fault::RaceWrite(b"1\n2\n3\n4\n5 other\n".to_vec()), 1);
    let r = ea.run(false).await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.merged, 1, "{r:?}");
    let want = "1 local\n2\n3\n4\n5 other\n";
    assert_eq!(read(a.path(), "n.md").as_deref(), Some(want));
    assert_eq!(remote.get("n.md").await.as_deref(), Some(want));

    // A save racing a remote edit: push_one gets 412 and falls back to a full run.
    remote.put("n.md", "1 local\n2\n3 remote\n4\n5 other\n").await;
    write(a.path(), "n.md", "1 local\n2\n3\n4\n5 other\nsix\n");
    let r = ea.push_one("n.md").await.unwrap();
    assert_eq!(r.merged, 1, "{r:?}");
    assert_eq!(read(a.path(), "n.md").as_deref(), Some("1 local\n2\n3 remote\n4\n5 other\nsix\n"));
}

#[tokio::test]
#[ignore]
async fn failed_or_partial_listing_aborts_without_deleting() {
    let remote = remote_or_skip!();
    let a = tempfile::tempdir().unwrap();
    let ea = remote.engine(a.path(), "A");
    write(a.path(), "top.md", "t\n");
    write(a.path(), "sub/x.md", "x\n");
    ea.run(false).await.unwrap();
    remote.put("sub/new.md", "n\n").await;

    remote.proxy.inject("PROPFIND", "/sub/", Fault::Status(500), 1);
    assert!(matches!(ea.run(true).await, Err(bedrock_sync::Error::Listing(_))));
    remote.proxy.inject("PROPFIND", "/sub/", Fault::Drop, 1);
    assert!(matches!(ea.run(true).await, Err(bedrock_sync::Error::Listing(_))));
    assert_eq!(files(a.path()), ["sub/x.md", "top.md"]);
    assert_eq!(remote.get("sub/x.md").await.as_deref(), Some("x\n"));

    let r = ea.run(false).await.unwrap();
    assert_eq!(r.downloaded, 1);
    assert_eq!(files(a.path()), ["sub/new.md", "sub/x.md", "top.md"]);
}

#[tokio::test]
#[ignore]
async fn dropped_upload_is_retried_on_the_next_run() {
    let remote = remote_or_skip!();
    let a = tempfile::tempdir().unwrap();
    let ea = remote.engine(a.path(), "A");
    write(a.path(), "a.md", "a\n");
    write(a.path(), "b.md", "b\n");
    remote.proxy.inject("PUT", "/b.md", Fault::Drop, 1);
    let r = ea.run(false).await.unwrap();
    assert_eq!((r.uploaded, r.errors.len()), (1, 1), "{r:?}");
    let r = ea.run(false).await.unwrap();
    assert_eq!((r.uploaded, r.errors.len()), (1, 0), "{r:?}");
    assert_eq!(remote.get("b.md").await.as_deref(), Some("b\n"));
}

#[tokio::test]
#[ignore]
async fn generic_webdav_mode_syncs_by_folder_url() {
    let remote = remote_or_skip!();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let ea = remote.engine_with(a.path(), "A", false, None);
    let eb = remote.engine_with(b.path(), "B", false, None);
    write(a.path(), "x/y.md", "y\n");
    ea.run(false).await.unwrap();
    eb.run(false).await.unwrap();
    assert_eq!(read(b.path(), "x/y.md").as_deref(), Some("y\n"));
    write(b.path(), "x/y.md", "y2\n");
    eb.run(false).await.unwrap();
    let r = ea.run(false).await.unwrap();
    assert_eq!(r.downloaded, 1);
    assert_eq!(read(a.path(), "x/y.md").as_deref(), Some("y2\n"));
    let r = ea.run(false).await.unwrap();
    assert_eq!(r, bedrock_sync::Report::default());
}

#[tokio::test]
#[ignore]
async fn login_flow_capabilities_and_push() {
    let remote = remote_or_skip!();
    let flow = nextcloud::login_start(&remote.env.url).await.unwrap();
    assert!(flow.login_url.starts_with("http"), "login url");
    assert!(flow.poll_endpoint.starts_with("http") && !flow.poll_token.is_empty());
    assert_eq!(nextcloud::login_poll(&flow).await.unwrap(), None, "not granted yet");

    let caps = nextcloud::capabilities(remote.direct.client()).await.unwrap();
    assert!(caps.version.is_some());
    let Some(ws) = caps.push_websocket else {
        eprintln!("server has no notify_push; skipping push check");
        return;
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (user, pass) = (remote.env.user.clone(), remote.env.pass.clone());
    let listener = tokio::spawn(async move {
        push::listen(&ws, &user, &pass, |e| {
            let _ = tx.send(e);
        })
        .await
    });
    let first = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.unwrap();
    assert_eq!(first, Some(PushEvent::Ready));
    remote.put("pushed.md", "p\n").await;
    let ev = tokio::time::timeout(Duration::from_secs(20), rx.recv()).await.unwrap();
    assert_eq!(ev, Some(PushEvent::File));
    listener.abort();
}
