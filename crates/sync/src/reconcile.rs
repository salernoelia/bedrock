//! Pure sync decisions: what to do with one path, how to resolve a two-sided change, and how
//! conflict copies are named. The engine and the property tests both use exactly these functions.

use bedrock_core::merge::merge3;

/// The last state both sides agreed on, as far as reconcile needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agreed<'a> {
    pub etag: &'a str,
    pub hash: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    None,
    Download,
    DeleteLocal,
    /// `if_match: None` means create-only (`If-None-Match: *`). Every upload is conditional so a
    /// concurrent remote write turns into a `412` instead of being overwritten.
    Upload {
        if_match: Option<String>,
    },
    /// Both sides changed. `with_base` tells whether a common ancestor exists.
    Merge {
        with_base: bool,
    },
    /// Conditional on the base ETag.
    DeleteRemote,
    /// Gone on both sides; only the base row remains.
    Forget,
}

/// Decides one path from its base, the local content hash and the remote ETag (`None` = absent).
pub fn reconcile(base: Option<Agreed<'_>>, local: Option<&str>, remote: Option<&str>) -> Op {
    let Some(base) = base else {
        return match (local, remote) {
            (Some(_), Some(_)) => Op::Merge { with_base: false },
            (Some(_), None) => Op::Upload { if_match: None },
            (None, Some(_)) => Op::Download,
            (None, None) => Op::None,
        };
    };
    let local_changed = local.map(|h| h != base.hash);
    let remote_changed = remote.map(|e| e != base.etag);
    match (local_changed, remote_changed) {
        (Some(false), Some(false)) => Op::None,
        (Some(false), Some(true)) => Op::Download,
        (Some(false), None) => Op::DeleteLocal,
        (Some(true), Some(false)) => Op::Upload { if_match: Some(base.etag.to_owned()) },
        (Some(true), Some(true)) => Op::Merge { with_base: true },
        (Some(true), None) => Op::Upload { if_match: None },
        (None, Some(false)) => Op::DeleteRemote,
        (None, Some(true)) => Op::Download,
        (None, None) => Op::Forget,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// Same content on both sides: record it as agreed.
    Adopt,
    /// Clean three-way merge of a note.
    Merged(String),
    /// The remote version keeps the name; the local one moves to a conflict copy.
    Conflict,
}

pub fn is_note(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"))
}

/// Two-sided changes: `base_text` is the last synced text of the note, when known.
pub fn resolve(path: &str, base_text: Option<&str>, local: &[u8], remote: &[u8]) -> Resolution {
    if local == remote {
        return Resolution::Adopt;
    }
    if !is_note(path) {
        return Resolution::Conflict;
    }
    let (Some(base), Ok(ours), Ok(theirs)) = (base_text, std::str::from_utf8(local), std::str::from_utf8(remote))
    else {
        return Resolution::Conflict;
    };
    match merge3(base, ours, theirs) {
        Some(m) => Resolution::Merged(m),
        None => Resolution::Conflict,
    }
}

/// `<name> (conflict <device> <stamp>).<ext>` in the same folder; `stamp` is `YYYY-MM-DD HHmm`.
/// A numeric suffix is added while `taken` reports the name as used.
pub fn conflict_name(path: &str, device: &str, stamp: &str, taken: impl Fn(&str) -> bool) -> String {
    let (folder, file) = match path.rsplit_once('/') {
        Some((d, f)) => (format!("{d}/"), f),
        None => (String::new(), path),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (file, String::new()),
    };
    // A slash in the device name would turn the copy into a path in another folder.
    let device = device.replace(['/', '\\'], "-");
    let make = |n: u32| {
        let suffix = if n == 0 { String::new() } else { format!(" {n}") };
        format!("{folder}{stem} (conflict {device} {stamp}{suffix}){ext}")
    };
    let mut n = 0;
    while taken(&make(n)) {
        n += 1;
    }
    make(n)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use proptest::prelude::*;

    use super::*;

    const B: Agreed<'static> = Agreed { etag: "e0", hash: "h0" };

    fn up(m: Option<&str>) -> Op {
        Op::Upload { if_match: m.map(str::to_owned) }
    }

    type Case = (Option<Agreed<'static>>, Option<&'static str>, Option<&'static str>, Op);

    /// Every cell of the reconcile table, plus the base-less rows it implies.
    #[test]
    fn table() {
        let cases: &[Case] = &[
            // local unchanged
            (Some(B), Some("h0"), Some("e0"), Op::None),
            (Some(B), Some("h0"), Some("e1"), Op::Download),
            (Some(B), Some("h0"), None, Op::DeleteLocal),
            // local changed
            (Some(B), Some("h1"), Some("e0"), up(Some("e0"))),
            (Some(B), Some("h1"), Some("e1"), Op::Merge { with_base: true }),
            (Some(B), Some("h1"), None, up(None)),
            // local deleted
            (Some(B), None, Some("e0"), Op::DeleteRemote),
            (Some(B), None, Some("e1"), Op::Download),
            (Some(B), None, None, Op::Forget),
            // local new (no base)
            (None, Some("h1"), None, up(None)),
            (None, Some("h1"), Some("e1"), Op::Merge { with_base: false }),
            // local absent (no base)
            (None, None, Some("e1"), Op::Download),
            (None, None, None, Op::None),
        ];
        for (base, local, remote, want) in cases {
            assert_eq!(&reconcile(*base, *local, *remote), want, "{base:?} {local:?} {remote:?}");
        }
    }

    #[test]
    fn resolutions() {
        assert_eq!(resolve("a.png", None, b"x", b"x"), Resolution::Adopt);
        assert_eq!(resolve("a.png", Some("x"), b"y", b"z"), Resolution::Conflict);
        assert_eq!(resolve("a.md", None, b"y", b"z"), Resolution::Conflict);
        assert_eq!(
            resolve("a.md", Some("1\n2\n3\n"), b"0\n1\n2\n3\n", b"1\n2\n3\n4\n"),
            Resolution::Merged("0\n1\n2\n3\n4\n".into())
        );
        assert_eq!(resolve("a.md", Some("1\n"), b"2\n", b"3\n"), Resolution::Conflict);
    }

    #[test]
    fn conflict_names() {
        let none = |_: &str| false;
        assert_eq!(conflict_name("d/n.md", "Mac", "2026-12-17 0930", none), "d/n (conflict Mac 2026-12-17 0930).md");
        assert_eq!(conflict_name("x.excalidraw.md", "a/b", "S", none), "x.excalidraw (conflict a-b S).md");
        assert_eq!(conflict_name("README", "M", "S", none), "README (conflict M S)");
        assert_eq!(conflict_name(".env", "M", "S", none), ".env (conflict M S)");
        let taken = |p: &str| p == "n (conflict M S).md";
        assert_eq!(conflict_name("n.md", "M", "S", taken), "n (conflict M S 1).md");
    }

    // ---- Model: two replicas and a server, driven only by `reconcile` and `resolve`. ----

    #[derive(Default)]
    struct Server {
        files: BTreeMap<String, (String, u64)>,
        next: u64,
    }

    impl Server {
        fn put(&mut self, path: &str, text: String) -> String {
            self.next += 1;
            self.files.insert(path.to_owned(), (text, self.next));
            self.next.to_string()
        }
    }

    #[derive(Clone)]
    struct Row {
        etag: String,
        hash: String,
        text: String,
    }

    struct Replica {
        device: &'static str,
        files: BTreeMap<String, String>,
        base: BTreeMap<String, Row>,
    }

    fn h(s: &str) -> String {
        bedrock_core::fsutil::hash(s.as_bytes())
    }

    impl Replica {
        fn new(device: &'static str) -> Self {
            Self { device, files: BTreeMap::new(), base: BTreeMap::new() }
        }

        fn agree(&mut self, path: &str, etag: String, text: &str) {
            self.base.insert(path.to_owned(), Row { etag, hash: h(text), text: text.to_owned() });
        }

        fn sync(&mut self, server: &mut Server) {
            let paths: BTreeSet<String> =
                self.files.keys().chain(self.base.keys()).chain(server.files.keys()).cloned().collect();
            for path in paths {
                let base = self.base.get(&path).cloned();
                let local = self.files.get(&path).map(|t| h(t));
                let remote = server.files.get(&path).map(|(_, e)| e.to_string());
                let agreed = base.as_ref().map(|r| Agreed { etag: &r.etag, hash: &r.hash });
                match reconcile(agreed, local.as_deref(), remote.as_deref()) {
                    Op::None => {}
                    Op::Download => {
                        let (text, etag) = server.files[&path].clone();
                        self.files.insert(path.clone(), text.clone());
                        self.agree(&path, etag.to_string(), &text);
                    }
                    Op::DeleteLocal => {
                        self.files.remove(&path);
                        self.base.remove(&path);
                    }
                    Op::Upload { if_match } => {
                        // The model runs one replica at a time, so preconditions always hold.
                        assert_eq!(if_match, remote);
                        let text = self.files[&path].clone();
                        let etag = server.put(&path, text.clone());
                        self.agree(&path, etag, &text);
                    }
                    Op::DeleteRemote => {
                        server.files.remove(&path);
                        self.base.remove(&path);
                    }
                    Op::Forget => {
                        self.base.remove(&path);
                    }
                    Op::Merge { with_base } => {
                        let ours = self.files[&path].clone();
                        let (theirs, etag) = server.files[&path].clone();
                        let base_text = base.filter(|_| with_base).map(|r| r.text);
                        match resolve(&path, base_text.as_deref(), ours.as_bytes(), theirs.as_bytes()) {
                            Resolution::Adopt => self.agree(&path, etag.to_string(), &ours),
                            Resolution::Merged(m) => {
                                self.files.insert(path.clone(), m.clone());
                                let etag = server.put(&path, m.clone());
                                self.agree(&path, etag, &m);
                            }
                            Resolution::Conflict => {
                                let taken = |p: &str| self.files.contains_key(p) || server.files.contains_key(p);
                                let copy = conflict_name(&path, self.device, "2026-12-17 0000", taken);
                                let copy_etag = server.put(&copy, ours.clone());
                                self.files.insert(copy.clone(), ours.clone());
                                self.agree(&copy, copy_etag, &ours);
                                self.files.insert(path.clone(), theirs.clone());
                                self.agree(&path, etag.to_string(), &theirs);
                            }
                        }
                    }
                }
            }
        }
    }

    #[derive(Debug, Clone)]
    enum Action {
        Edit { a: bool, file: u8, prepend: bool },
        Delete { a: bool, file: u8 },
        Sync { a: bool },
    }

    fn action(deletes: bool) -> impl Strategy<Value = Action> {
        let edit =
            (any::<bool>(), 0u8..3, any::<bool>()).prop_map(|(a, file, prepend)| Action::Edit { a, file, prepend });
        let sync = any::<bool>().prop_map(|a| Action::Sync { a });
        let delete = (any::<bool>(), 0u8..3).prop_map(|(a, file)| Action::Delete { a, file });
        if deletes { prop_oneof![3 => edit, 2 => sync, 1 => delete].boxed() } else { prop_oneof![edit, sync].boxed() }
    }

    /// Plays the actions, then lets both replicas sync until quiet. Returns every token written.
    fn play(actions: &[Action]) -> (Replica, Replica, Server, Vec<String>) {
        let (mut a, mut b, mut server) = (Replica::new("A"), Replica::new("B"), Server::default());
        let mut tokens = Vec::new();
        for act in actions {
            match act {
                Action::Edit { a: on_a, file, prepend } => {
                    let r = if *on_a { &mut a } else { &mut b };
                    let token = format!("t{}", tokens.len());
                    let text = r.files.entry(format!("f{file}.md")).or_default();
                    *text = if *prepend { format!("{token}\n{text}") } else { format!("{text}{token}\n") };
                    tokens.push(token);
                }
                Action::Delete { a: on_a, file } => {
                    let r = if *on_a { &mut a } else { &mut b };
                    r.files.remove(&format!("f{file}.md"));
                }
                Action::Sync { a: true } => a.sync(&mut server),
                Action::Sync { a: false } => b.sync(&mut server),
            }
        }
        for _ in 0..2 {
            a.sync(&mut server);
            b.sync(&mut server);
        }
        (a, b, server, tokens)
    }

    fn assert_converged(a: &Replica, b: &Replica, server: &Server) {
        let on_server: BTreeMap<String, String> =
            server.files.iter().map(|(p, (t, _))| (p.clone(), t.clone())).collect();
        assert_eq!(a.files, on_server);
        assert_eq!(b.files, on_server);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn edits_converge_and_lose_nothing(actions in proptest::collection::vec(action(false), 0..40)) {
            let (a, b, server, tokens) = play(&actions);
            assert_converged(&a, &b, &server);
            let everything: String = a.files.values().cloned().collect();
            for t in tokens {
                prop_assert!(everything.lines().any(|l| l == t), "lost {t}");
            }
        }

        #[test]
        fn edits_and_deletes_converge(actions in proptest::collection::vec(action(true), 0..40)) {
            let (a, b, server, _) = play(&actions);
            assert_converged(&a, &b, &server);
        }
    }
}
