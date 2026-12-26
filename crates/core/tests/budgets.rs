//! Speed budgets on a generated vault (10 000 notes, ~100 MB). Release build only:
//! `cargo test -p bedrock-core --release --test budgets -- --ignored --nocapture`.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use bedrock_core::config::DirSettings;
use bedrock_core::search::Query;
use bedrock_core::switcher;
use bedrock_core::vault::Vault;

fn generate(root: &std::path::Path, notes: usize) {
    let filler = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(160);
    for i in 0..notes {
        let folder = root.join(format!("folder{}", i % 50));
        std::fs::create_dir_all(&folder).unwrap();
        let text = format!(
            "---\ntags: [t{}]\n---\n# Note {i}\n\nLinks [[Note {}]] and [[Note {}]] #inline{}\n\n{filler}\n",
            i % 40,
            (i + 1) % notes,
            (i * 7) % notes,
            i % 13
        );
        std::fs::write(folder.join(format!("Note {i}.md")), text).unwrap();
    }
}

#[test]
#[ignore]
fn budgets() {
    let dir = tempfile::tempdir().unwrap();
    generate(dir.path(), 10_000);
    let db = dir.path().join(".cache/index.db");

    let t = Instant::now();
    let vault = Vault::open(dir.path(), DirSettings::default(), &db).unwrap();
    vault.reconcile().unwrap();
    let full = t.elapsed();

    drop(vault);
    let t = Instant::now();
    let vault = Vault::open(dir.path(), DirSettings::default(), &db).unwrap();
    let cached_open = t.elapsed();
    let t = Instant::now();
    vault.reconcile().unwrap();
    let cached_reconcile = t.elapsed();

    let candidates = vault.switch_candidates();
    let t = Instant::now();
    for q in ["n", "no", "not", "note", "note 9", "note 99", "note 999"] {
        switcher::files(q, &candidates, 50);
    }
    let switcher_per_key = t.elapsed() / 7;

    let go = AtomicBool::new(false);
    let search = |text: &str| {
        let t = Instant::now();
        vault.search(&Query { text: text.into(), ..Default::default() }, &go).unwrap();
        t.elapsed()
    };
    let search_first = search("inline7");
    let (search_word, search_letter, search_nothing) = (search("inline7"), search("e"), search("zzz"));

    let t = Instant::now();
    let bl = vault.backlinks("folder1/Note 1.md").unwrap();
    let backlinks = t.elapsed();

    println!("full index      {full:?} (budget 3 s)");
    println!("cached open     {cached_open:?} + reconcile {cached_reconcile:?} (budget 150 ms switch, 400 ms launch)");
    println!("switcher/key    {switcher_per_key:?} (budget 10 ms)");
    println!("search, cold    {search_first:?}");
    println!(
        "search per key  word {search_word:?} letter {search_letter:?} nothing {search_nothing:?} (budget 100 ms)"
    );
    println!("backlinks       {backlinks:?} ({} results)", bl.len());
    assert!(full.as_secs_f64() < 3.0);
    assert!(switcher_per_key.as_millis() < 10);
    assert!(search_word.max(search_letter).max(search_nothing).as_millis() < 100);
}
