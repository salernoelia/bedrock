//! Sync against a plain WebDAV server (e.g. `webdav` in dev/compose.yaml). Needs BEDROCK_DAV_URL (a folder
//! URL), BEDROCK_DAV_USER and BEDROCK_DAV_PASS; run with `--ignored`.

// Test-only code: failing loudly is the point.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;

use bedrock_dav::Client;
use bedrock_dav::webdav::Folder;
use bedrock_sync::{Config, Engine, Report};

#[tokio::test]
#[ignore]
async fn plain_webdav_round_trip() {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (Some(url), Some(user), Some(pass)) =
        (get("BEDROCK_DAV_URL"), get("BEDROCK_DAV_USER"), get("BEDROCK_DAV_PASS"))
    else {
        eprintln!("BEDROCK_DAV_* not set; skipping");
        return;
    };
    let client = Client::new(&url, &user, &pass).unwrap();
    let root = client.url(&format!("bedrock-test-{}/", uuid::Uuid::new_v4().simple())).unwrap().to_string();
    let folder = Folder::new(client.clone(), &root).unwrap();
    client.request("MKCOL", &root, &[], None).await.unwrap();

    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let engine = |dir: &std::path::Path, device: &str| {
        fs::create_dir_all(dir.join("local")).unwrap();
        Engine::new(Config {
            local_root: dir.join("local"),
            db_path: dir.join("index.db"),
            client: client.clone(),
            account: format!("{url}|{user}"),
            remote_root: root.clone(),
            device: device.into(),
            ignore: vec!["*.tmp".into()],
            max_file_size: Some(1000),
            nextcloud: false,
        })
        .unwrap()
    };
    let (ea, eb) = (engine(a.path(), "A"), engine(b.path(), "B"));
    let la = a.path().join("local");
    let lb = b.path().join("local");
    fs::create_dir_all(la.join("d")).unwrap();
    fs::write(la.join("d/n.md"), "1\n2\n3\n").unwrap();
    fs::write(la.join("skip.tmp"), "ignored").unwrap();
    fs::write(la.join("big.bin"), vec![0u8; 2000]).unwrap();

    let r = ea.run(false).await.unwrap();
    assert_eq!(r.uploaded, 1, "{r:?}");
    let r = eb.run(false).await.unwrap();
    assert_eq!(r.downloaded, 1, "{r:?}");
    assert_eq!(fs::read_to_string(lb.join("d/n.md")).unwrap(), "1\n2\n3\n");
    assert!(!lb.join("skip.tmp").exists() && !lb.join("big.bin").exists());

    fs::write(la.join("d/n.md"), "0\n1\n2\n3\n").unwrap();
    fs::write(lb.join("d/n.md"), "1\n2\n3\n4\n").unwrap();
    ea.run(false).await.unwrap();
    let r = eb.run(false).await.unwrap();
    assert_eq!(r.merged, 1, "{r:?}");
    ea.run(false).await.unwrap();
    assert_eq!(fs::read_to_string(la.join("d/n.md")).unwrap(), "0\n1\n2\n3\n4\n");
    assert_eq!(ea.run(false).await.unwrap(), Report::default());

    fs::remove_file(lb.join("d/n.md")).unwrap();
    let r = eb.run(false).await.unwrap();
    assert!(r.needs_confirmation.is_some(), "deleting the only file trips the guard");
    eb.run(true).await.unwrap();
    let r = ea.run(true).await.unwrap();
    assert_eq!(r.deleted_local, 1, "{r:?}");
    assert!(!la.join("d/n.md").exists());

    folder.delete("", None).await.unwrap();
}
