//! The sync run and the single-file push after a save.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bedrock_core::fsutil::{self, write_atomic};
use bedrock_core::walk::{self, Ignore};
use bedrock_dav::Client;
use bedrock_dav::webdav::{Depth, Entry, Folder, Precondition, Written};
use futures_util::{StreamExt, stream};
use serde::Serialize;

use crate::reconcile::{Agreed, Op, Resolution, conflict_name, is_note, reconcile, resolve};
use crate::state::{BaseRow, State};
use crate::{Error, Result, io_at};

const CONCURRENCY: usize = 4;
/// Notes up to this size keep their synced text as the base for later three-way merges.
const MAX_BASE_TEXT: usize = 2 * 1024 * 1024;
const FULL_WALK_EVERY_MS: i64 = 24 * 60 * 60 * 1000;
const FULL_WALK_KEY: &str = "last_full_walk_ms";
/// Deletion guard: more than this many files, or more than a tenth of a side, needs confirmation.
const MAX_UNCONFIRMED_DELETES: usize = 20;

pub struct Config {
    pub local_root: PathBuf,
    /// The directory's `index.db`; sync keeps its own tables there.
    pub db_path: PathBuf,
    pub client: Client,
    /// The account's identity (`server|user`); base rows recorded for another account or folder are dropped.
    pub account: String,
    /// Below the client's base (`bedrock_dav::webdav::nextcloud_files_path`) or a full folder URL.
    pub remote_root: String,
    /// Shown in conflict copy names.
    pub device: String,
    pub ignore: Vec<String>,
    /// Files above this size (bytes) are left alone on both sides.
    pub max_file_size: Option<u64>,
    /// Enables the ETag-tree fast path and fileid move detection.
    pub nextcloud: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PendingDeletions {
    pub deletes_local: Vec<String>,
    pub deletes_remote: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub moved: usize,
    pub merged: usize,
    /// Conflict copies created, directory-relative.
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
    /// Local paths written, renamed or deleted, for reindexing and reloading open notes.
    pub changed_local: Vec<String>,
    /// Set when the deletion guard held deletions back; nothing was deleted on either side.
    pub needs_confirmation: Option<PendingDeletions>,
}

impl Report {
    fn absorb(&mut self, o: Report) {
        self.uploaded += o.uploaded;
        self.downloaded += o.downloaded;
        self.deleted_local += o.deleted_local;
        self.deleted_remote += o.deleted_remote;
        self.moved += o.moved;
        self.merged += o.merged;
        self.conflicts.extend(o.conflicts);
        self.errors.extend(o.errors);
        self.changed_local.extend(o.changed_local);
        if o.needs_confirmation.is_some() {
            self.needs_confirmation = o.needs_confirmation;
        }
    }
}

#[derive(Default)]
struct Done {
    report: Report,
    /// Remote writes change folder ETags, so the listing of this pass must not be stored.
    remote_written: bool,
}

impl Done {
    fn absorb(&mut self, o: Done) {
        self.report.absorb(o.report);
        self.remote_written |= o.remote_written;
    }
}

struct LocalFile {
    hash: String,
    size: u64,
}

#[derive(Clone)]
struct RemoteFile {
    etag: String,
    fileid: Option<String>,
    size: u64,
    /// Seconds; 0 when unknown.
    mtime: i64,
}

impl From<Entry> for RemoteFile {
    fn from(e: Entry) -> Self {
        Self { etag: e.etag, fileid: e.fileid, size: e.size, mtime: e.mtime }
    }
}

struct Listing {
    files: HashMap<String, RemoteFile>,
    /// Folder ETags to store once the pass ends clean (Nextcloud only).
    dirs: Option<HashMap<String, String>>,
    full: bool,
}

enum Work {
    Path { path: String, op: Op, local: Option<String>, remote: Option<RemoteFile> },
    Move { from: String, to: String, etag: String },
}

impl Work {
    fn key(&self) -> &str {
        match self {
            Work::Path { path, .. } => path,
            Work::Move { to, .. } => to,
        }
    }
}

/// A file as read from disk, with the size and mtime seen before reading so a later edit is noticed.
struct Read {
    bytes: Vec<u8>,
    size: u64,
    mtime: i64,
}

pub struct Engine {
    root: PathBuf,
    folder: Folder,
    state: State,
    ignore: Ignore,
    device: String,
    max_file_size: Option<u64>,
    nextcloud: bool,
    // Runs and pushes share base rows; serializing them keeps every decision based on fresh state.
    lock: tokio::sync::Mutex<()>,
}

impl Engine {
    pub fn new(cfg: Config) -> Result<Self> {
        let folder = Folder::new(cfg.client, &cfg.remote_root)?;
        let state = State::open(&cfg.db_path)?;
        state.bind(&format!("{}|{}", cfg.account, folder.root()))?;
        Ok(Self {
            folder,
            state,
            ignore: Ignore::new(&cfg.ignore)?,
            root: cfg.local_root,
            device: cfg.device,
            max_file_size: cfg.max_file_size,
            nextcloud: cfg.nextcloud,
            lock: tokio::sync::Mutex::new(()),
        })
    }

    /// One full sync. With `confirm_deletions` false, a run that would delete many files deletes nothing
    /// and reports them in `needs_confirmation`.
    pub async fn run(&self, confirm_deletions: bool) -> Result<Report> {
        let _guard = self.lock.lock().await;
        self.run_locked(confirm_deletions).await
    }

    /// Uploads one file right after a local save, without listing. Falls back to a full run when the
    /// remote changed (`412`) or the file is gone.
    pub async fn push_one(&self, rel_path: &str) -> Result<Report> {
        let _guard = self.lock.lock().await;
        if self.ignore.is_ignored(rel_path) {
            return Ok(Report::default());
        }
        let Some(read) = self.read_local(rel_path)? else { return self.run_locked(false).await };
        if self.too_big(Some(read.size)) {
            return Ok(Report::default());
        }
        let base = self.state.base(rel_path)?;
        if base.as_ref().is_some_and(|b| b.hash == fsutil::hash(&read.bytes)) {
            return Ok(Report::default());
        }
        let cond = base.as_ref().map_or(Precondition::IfNoneMatch, |b| Precondition::IfMatch(&b.etag));
        let replaced = base.as_ref().map(|b| b.mtime / 1000);
        let mut done = Done::default();
        match self.upload(rel_path, read, cond, replaced, base.as_ref().and_then(|b| b.fileid.clone()), &mut done).await
        {
            Ok(()) => Ok(Report { uploaded: 1, ..Report::default() }),
            Err(Error::Dav(e)) if e.status() == Some(412) => self.run_locked(false).await,
            Err(e) => Err(e),
        }
    }

    async fn run_locked(&self, confirm: bool) -> Result<Report> {
        let mut report = Report::default();
        // Our own uploads change folder ETags; one more pass confirms them, so the next run's
        // no-change check is a single request again.
        for _ in 0..3 {
            let done = self.pass(confirm).await?;
            let again = done.remote_written && done.report.errors.is_empty();
            report.absorb(done.report);
            if !again {
                break;
            }
        }
        Ok(report)
    }

    async fn pass(&self, confirm: bool) -> Result<Done> {
        let mut bases = self.state.bases()?;
        let listing = self.list_remote(&bases).await?;
        let remote = listing.files;
        let mut local = self.scan_local(&bases)?;
        let mut done = Done::default();
        let mut work = Vec::new();
        let mut claimed = HashSet::new();
        if self.nextcloud {
            self.adopt_remote_moves(&mut bases, &mut local, &remote, &mut done.report)?;
            work.extend(local_moves(&bases, &local, &remote, &mut claimed));
        }

        let paths: BTreeSet<&String> = bases.keys().chain(local.keys()).chain(remote.keys()).collect();
        for path in paths {
            if claimed.contains(path.as_str()) || self.ignore.is_ignored(path) {
                continue;
            }
            let (b, l, r) = (bases.get(path), local.get(path), remote.get(path));
            if self.too_big(l.map(|l| l.size)) || self.too_big(r.map(|r| r.size)) {
                continue;
            }
            let agreed = b.map(|b| Agreed { etag: &b.etag, hash: &b.hash });
            let op = reconcile(agreed, l.map(|l| l.hash.as_str()), r.map(|r| r.etag.as_str()));
            if op != Op::None {
                work.push(Work::Path { path: path.clone(), op, local: l.map(|l| l.hash.clone()), remote: r.cloned() });
            }
        }

        let deletes = |want: &Op| -> Vec<String> {
            work.iter()
                .filter_map(|w| match w {
                    Work::Path { path, op, .. } if op == want => Some(path.clone()),
                    _ => None,
                })
                .collect()
        };
        let (del_local, del_remote) = (deletes(&Op::DeleteLocal), deletes(&Op::DeleteRemote));
        let trips = |n: usize, total: usize| n > MAX_UNCONFIRMED_DELETES || n * 10 > total;
        if !confirm && (trips(del_local.len(), local.len()) || trips(del_remote.len(), remote.len())) {
            work.retain(|w| !matches!(w, Work::Path { op: Op::DeleteLocal | Op::DeleteRemote, .. }));
            done.report.needs_confirmation =
                Some(PendingDeletions { deletes_local: del_local, deletes_remote: del_remote });
        }

        let remote_paths: HashSet<String> = remote.keys().cloned().collect();
        let (notes, rest): (Vec<_>, Vec<_>) = work.into_iter().partition(|w| is_note(w.key()));
        for phase in [notes, rest] {
            let results: Vec<Done> =
                stream::iter(phase).map(|w| self.exec(w, &remote_paths)).buffer_unordered(CONCURRENCY).collect().await;
            for r in results {
                done.absorb(r);
            }
        }

        let clean = done.report.errors.is_empty() && done.report.needs_confirmation.is_none() && !done.remote_written;
        if let Some(dirs) = listing.dirs.filter(|_| clean) {
            self.state.replace_dir_etags(&dirs)?;
        }
        if listing.full {
            self.state.set_meta(FULL_WALK_KEY, &now_ms().to_string())?;
        }
        Ok(done)
    }

    // ---- listing ----

    async fn list_remote(&self, bases: &HashMap<String, BaseRow>) -> Result<Listing> {
        let stored = if self.nextcloud { self.state.dir_etags()? } else { HashMap::new() };
        let last_full = self.state.meta(FULL_WALK_KEY)?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let full = !self.nextcloud || stored.is_empty() || now_ms() - last_full > FULL_WALK_EVERY_MS;
        if !full {
            let root = self.folder.propfind("", Depth::Zero).await.map_err(|e| Error::Listing(format!("/: {e}")))?;
            let etag = root.into_iter().find(|e| e.path.is_empty()).map(|e| e.etag);
            if etag.is_some() && etag.as_ref() == stored.get("") {
                return Ok(Listing { files: self.files_from_base(bases, ""), dirs: None, full });
            }
        }

        let mut files = HashMap::new();
        let mut dirs = HashMap::new();
        let mut frontier = vec![String::new()];
        while !frontier.is_empty() {
            let listed: Vec<(String, bedrock_dav::Result<Vec<Entry>>)> = stream::iter(frontier)
                .map(|d| async move {
                    let r = self.folder.propfind(&d, Depth::One).await;
                    (d, r)
                })
                .buffer_unordered(CONCURRENCY)
                .collect()
                .await;
            let mut next = Vec::new();
            for (dir, res) in listed {
                let entries = res.map_err(|e| Error::Listing(format!("/{dir}: {e}")))?;
                // A folder missing from its own listing means the response is not what we asked for.
                if !entries.iter().any(|e| e.path == dir && e.is_dir) {
                    return Err(Error::Listing(format!("/{dir}: folder missing from its own listing")));
                }
                for e in entries {
                    if e.path == dir {
                        dirs.insert(dir.clone(), e.etag);
                    } else if self.ignore.is_ignored(&e.path) {
                        continue;
                    } else if !e.is_dir {
                        files.insert(e.path.clone(), RemoteFile::from(e));
                    } else if !full && stored.get(&e.path) == Some(&e.etag) {
                        // Nextcloud propagates ETags upward: an unchanged folder has an unchanged subtree.
                        files.extend(self.files_from_base(bases, &e.path));
                        let prefix = format!("{}/", e.path);
                        dirs.extend(
                            stored.iter().filter(|(p, _)| p.starts_with(&prefix)).map(|(p, t)| (p.clone(), t.clone())),
                        );
                        dirs.insert(e.path, e.etag);
                    } else {
                        next.push(e.path);
                    }
                }
            }
            frontier = next;
        }
        Ok(Listing { files, dirs: self.nextcloud.then_some(dirs), full })
    }

    /// Remote state of files under `prefix` taken from base rows, for subtrees known to be unchanged.
    fn files_from_base(&self, bases: &HashMap<String, BaseRow>, prefix: &str) -> HashMap<String, RemoteFile> {
        let prefix = if prefix.is_empty() { String::new() } else { format!("{prefix}/") };
        bases
            .values()
            .filter(|b| b.path.starts_with(&prefix) && !self.ignore.is_ignored(&b.path))
            .map(|b| {
                (b.path.clone(), RemoteFile { etag: b.etag.clone(), fileid: b.fileid.clone(), size: b.size, mtime: 0 })
            })
            .collect()
    }

    // ---- local ----

    fn abs(&self, rel: &str) -> Result<PathBuf> {
        Ok(fsutil::resolve(&self.root, rel)?)
    }

    fn too_big(&self, size: Option<u64>) -> bool {
        matches!((self.max_file_size, size), (Some(max), Some(s)) if s > max)
    }

    /// Hashes only files whose size or mtime differ from base. Any read error aborts the pass, since a
    /// missing entry would read as a deletion.
    fn scan_local(&self, bases: &HashMap<String, BaseRow>) -> Result<HashMap<String, LocalFile>> {
        let mut out = HashMap::new();
        for e in walk::walk(&self.root, &self.ignore)? {
            let hash = match bases.get(&e.path) {
                Some(b) if b.size == e.size && b.mtime == e.mtime => b.hash.clone(),
                _ => {
                    let abs = self.abs(&e.path)?;
                    fsutil::hash(&fs::read(&abs).map_err(io_at(&abs))?)
                }
            };
            out.insert(e.path, LocalFile { hash, size: e.size });
        }
        Ok(out)
    }

    fn read_local(&self, rel: &str) -> Result<Option<Read>> {
        let abs = self.abs(rel)?;
        let meta = match fs::metadata(&abs) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_at(&abs)(e)),
        };
        match fs::read(&abs) {
            Ok(bytes) => Ok(Some(Read { bytes, size: meta.len(), mtime: walk::mtime_ms(&meta) })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_at(&abs)(e)),
        }
    }

    /// Fails when the file no longer has the content reconcile saw, so a user edit made during the run is
    /// never overwritten or deleted.
    fn ensure_local(&self, rel: &str, expected: Option<&str>) -> Result<()> {
        let current = self.read_local(rel)?.map(|r| fsutil::hash(&r.bytes));
        if current.as_deref() == expected { Ok(()) } else { Err(Error::LocalChanged(rel.to_owned())) }
    }

    /// Writes downloaded content, giving it the remote mtime so all devices agree on it.
    fn write_local(&self, rel: &str, bytes: &[u8], mtime_secs: i64) -> Result<Read> {
        let abs = self.abs(rel)?;
        write_atomic(&abs, bytes)?;
        if mtime_secs > 0 {
            let t = UNIX_EPOCH + Duration::from_secs(mtime_secs as u64);
            fs::File::options().write(true).open(&abs).and_then(|f| f.set_modified(t)).map_err(io_at(&abs))?;
        }
        let meta = fs::metadata(&abs).map_err(io_at(&abs))?;
        // If someone wrote in between, a mismatched size forces a re-hash on the next scan.
        let mtime = if meta.len() == bytes.len() as u64 { walk::mtime_ms(&meta) } else { -1 };
        Ok(Read { bytes: bytes.to_vec(), size: meta.len(), mtime })
    }

    fn remove_local(&self, rel: &str) -> Result<()> {
        let abs = self.abs(rel)?;
        match fs::remove_file(&abs) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io_at(&abs)(e)),
            _ => {}
        }
        self.prune_dirs(&abs);
        Ok(())
    }

    /// Removes folders left empty by a delete or move; stops at the first non-empty one.
    fn prune_dirs(&self, abs: &Path) {
        let mut dir = abs.parent();
        while let Some(d) = dir {
            if d == self.root || fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }

    fn record(&self, rel: &str, etag: String, fileid: Option<String>, hash: String, read: &Read) -> Result<()> {
        let text = (is_note(rel) && read.bytes.len() <= MAX_BASE_TEXT)
            .then(|| std::str::from_utf8(&read.bytes).ok())
            .flatten();
        let row = BaseRow { path: rel.to_owned(), etag, fileid, hash, size: read.size, mtime: read.mtime };
        self.state.put_base(&row, text)
    }

    // ---- moves ----

    /// A known fileid at a new remote path renames the unchanged local file instead of re-downloading it.
    fn adopt_remote_moves(
        &self,
        bases: &mut HashMap<String, BaseRow>,
        local: &mut HashMap<String, LocalFile>,
        remote: &HashMap<String, RemoteFile>,
        report: &mut Report,
    ) -> Result<()> {
        let by_fileid: HashMap<&str, &BaseRow> =
            bases.values().filter_map(|b| b.fileid.as_deref().map(|f| (f, b))).collect();
        let mut moves = Vec::new();
        for (path, r) in remote {
            if bases.contains_key(path) || local.contains_key(path) || self.ignore.is_ignored(path) {
                continue;
            }
            let Some(old) = r.fileid.as_deref().and_then(|f| by_fileid.get(f)) else { continue };
            let unchanged = local.get(&old.path).is_some_and(|l| l.hash == old.hash);
            if unchanged && !remote.contains_key(&old.path) {
                moves.push((old.path.clone(), path.clone()));
            }
        }
        for (from, to) in moves {
            let (src, dst) = (self.abs(&from)?, self.abs(&to)?);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(io_at(parent))?;
            }
            fs::rename(&src, &dst).map_err(io_at(&src))?;
            self.prune_dirs(&src);
            // The old ETag moves along; reconcile at the new path then sees whether content changed too.
            self.state.rename_base(&from, &to, None)?;
            if let Some(mut b) = bases.remove(&from) {
                b.path = to.clone();
                bases.insert(to.clone(), b);
            }
            if let Some(l) = local.remove(&from) {
                local.insert(to.clone(), l);
            }
            report.moved += 1;
            report.changed_local.extend([from, to]);
        }
        Ok(())
    }

    // ---- execution ----

    async fn exec(&self, work: Work, remote_paths: &HashSet<String>) -> Done {
        let mut done = Done::default();
        let mut res = self.apply(&work, remote_paths, &mut done).await;
        if matches!(&res, Err(Error::Dav(e)) if e.status() == Some(412)) {
            // The guard: the remote changed after listing; decide again from fresh state.
            let paths = match &work {
                Work::Path { path, .. } => vec![path.clone()],
                Work::Move { from, to, .. } => vec![from.clone(), to.clone()],
            };
            res = self.retry(&paths, remote_paths, &mut done).await;
        }
        if let Err(e) = res {
            done.report.errors.push(format!("{}: {e}", work.key()));
        }
        done
    }

    async fn retry(&self, paths: &[String], remote_paths: &HashSet<String>, done: &mut Done) -> Result<()> {
        for path in paths {
            let base = self.state.base(path)?;
            let local = self.read_local(path)?.map(|r| fsutil::hash(&r.bytes));
            let remote = self.folder.stat(path).await?.filter(|e| !e.is_dir).map(RemoteFile::from);
            let agreed = base.as_ref().map(|b| Agreed { etag: &b.etag, hash: &b.hash });
            let op = reconcile(agreed, local.as_deref(), remote.as_ref().map(|r| r.etag.as_str()));
            let work = Work::Path { path: path.clone(), op, local, remote };
            self.apply(&work, remote_paths, done).await?;
        }
        Ok(())
    }

    async fn apply(&self, work: &Work, remote_paths: &HashSet<String>, done: &mut Done) -> Result<()> {
        let (path, op, local, remote) = match work {
            Work::Move { from, to, etag } => {
                let new_etag = match self.folder.mv(from, to, Some(etag)).await? {
                    Some(e) => Some(e),
                    None => self.folder.stat(to).await?.map(|e| e.etag),
                };
                self.state.rename_base(from, to, new_etag.as_deref())?;
                done.report.moved += 1;
                done.remote_written = true;
                return Ok(());
            }
            Work::Path { path, op, local, remote } => (path.as_str(), op, local.as_deref(), remote.as_ref()),
        };
        match op {
            Op::None => {}
            Op::Download => self.download(path, local, remote, done).await?,
            Op::Upload { if_match } => {
                let Some(read) = self.read_local(path)? else { return Err(Error::LocalChanged(path.to_owned())) };
                let cond = if_match.as_deref().map_or(Precondition::IfNoneMatch, Precondition::IfMatch);
                // The replaced remote version's mtime: from the listing, else from base, which mirrors it.
                let replaced = match (if_match, remote) {
                    (None, _) => None,
                    (Some(_), Some(r)) if r.mtime > 0 => Some(r.mtime),
                    (Some(_), _) => self.state.base(path)?.map(|b| b.mtime / 1000),
                };
                self.upload(path, read, cond, replaced, remote.and_then(|r| r.fileid.clone()), done).await?;
                done.report.uploaded += 1;
            }
            Op::DeleteLocal => {
                self.ensure_local(path, local)?;
                self.remove_local(path)?;
                self.state.remove_base(path)?;
                done.report.deleted_local += 1;
                done.report.changed_local.push(path.to_owned());
            }
            Op::DeleteRemote => {
                let base = self.state.base(path)?;
                self.folder.delete(path, base.as_ref().map(|b| b.etag.as_str())).await?;
                self.state.remove_base(path)?;
                done.report.deleted_remote += 1;
                done.remote_written = true;
            }
            Op::Forget => self.state.remove_base(path)?,
            Op::Merge { with_base } => self.merge(path, *with_base, remote, remote_paths, done).await?,
        }
        Ok(())
    }

    /// `replaced` is the mtime (seconds) of the remote version this upload overwrites.
    async fn upload(
        &self,
        rel: &str,
        mut read: Read,
        cond: Precondition<'_>,
        replaced: Option<i64>,
        fileid: Option<String>,
        done: &mut Done,
    ) -> Result<()> {
        let hash = fsutil::hash(&read.bytes);
        // Nextcloud derives a file's ETag from mtime, size and inode. With the same size and a reused inode,
        // an upload stamped with the replaced version's mtime would keep its ETag, and another device's
        // stale `If-Match` would then overwrite this version. A different mtime always changes the ETag.
        let mut secs = read.mtime.div_euclid(1000);
        if replaced == Some(secs) {
            secs += 1;
        }
        let written = self.folder.put(rel, read.bytes.clone(), cond, Some(secs)).await?;
        done.remote_written = true;
        if secs != read.mtime.div_euclid(1000) {
            read.mtime = self.stamp_mtime(rel, &read, secs)?;
        }
        let (etag, fileid) = self.written_meta(rel, written, fileid).await?;
        self.record(rel, etag, fileid, hash, &read)
    }

    /// Gives the local file the mtime sent to the server, keeping base mtimes equal to remote ones, unless
    /// the file changed since it was read. Returns the mtime (ms) to record.
    fn stamp_mtime(&self, rel: &str, read: &Read, secs: i64) -> Result<i64> {
        let abs = self.abs(rel)?;
        let meta = fs::metadata(&abs).map_err(io_at(&abs))?;
        if meta.len() != read.size || walk::mtime_ms(&meta) != read.mtime {
            return Ok(read.mtime);
        }
        let t = UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64);
        fs::File::options().write(true).open(&abs).and_then(|f| f.set_modified(t)).map_err(io_at(&abs))?;
        Ok(secs * 1000)
    }

    /// ETag and fileid of a just-written file; servers that do not return them get one depth-0 lookup.
    async fn written_meta(&self, rel: &str, w: Written, fileid: Option<String>) -> Result<(String, Option<String>)> {
        if let Some(etag) = w.etag {
            return Ok((etag, w.fileid.or(fileid)));
        }
        let e = self.folder.stat(rel).await?.ok_or_else(|| Error::LocalChanged(rel.to_owned()))?;
        Ok((e.etag, e.fileid.or(w.fileid).or(fileid)))
    }

    async fn download(
        &self,
        rel: &str,
        local: Option<&str>,
        remote: Option<&RemoteFile>,
        done: &mut Done,
    ) -> Result<()> {
        let d = self.folder.get(rel).await?;
        // The GET's own ETag describes exactly these bytes, even if the file changed since listing.
        let etag = d.etag.or_else(|| remote.map(|r| r.etag.clone())).unwrap_or_default();
        let fileid = remote.and_then(|r| r.fileid.clone());
        let hash = fsutil::hash(&d.body);
        let read = if local == Some(hash.as_str()) {
            self.read_local(rel)?.ok_or_else(|| Error::LocalChanged(rel.to_owned()))?
        } else {
            self.ensure_local(rel, local)?;
            let read = self.write_local(rel, &d.body, remote.map_or(0, |r| r.mtime))?;
            done.report.downloaded += 1;
            done.report.changed_local.push(rel.to_owned());
            read
        };
        self.record(rel, etag, fileid, hash, &read)
    }

    async fn merge(
        &self,
        rel: &str,
        with_base: bool,
        remote: Option<&RemoteFile>,
        remote_paths: &HashSet<String>,
        done: &mut Done,
    ) -> Result<()> {
        let d = self.folder.get(rel).await?;
        let remote_etag = d.etag.clone().or_else(|| remote.map(|r| r.etag.clone())).unwrap_or_default();
        let fileid = remote.and_then(|r| r.fileid.clone());
        let remote_mtime = remote.map_or(0, |r| r.mtime);
        let Some(ours) = self.read_local(rel)? else { return Err(Error::LocalChanged(rel.to_owned())) };
        let ours_hash = fsutil::hash(&ours.bytes);
        let base_text = if with_base { self.state.base_text(rel)? } else { None };
        match resolve(rel, base_text.as_deref(), &ours.bytes, &d.body) {
            Resolution::Adopt => self.record(rel, remote_etag, fileid, ours_hash, &ours)?,
            Resolution::Merged(m) => {
                let merged = m.into_bytes();
                let same_as_remote = merged == d.body;
                let read = if merged == ours.bytes {
                    ours
                } else {
                    self.ensure_local(rel, Some(&ours_hash))?;
                    done.report.changed_local.push(rel.to_owned());
                    self.write_local(rel, &merged, if same_as_remote { remote_mtime } else { 0 })?
                };
                if same_as_remote {
                    self.record(rel, remote_etag, fileid, fsutil::hash(&merged), &read)?;
                } else {
                    let cond = Precondition::IfMatch(&remote_etag);
                    self.upload(rel, read, cond, Some(remote_mtime), fileid, done).await?;
                }
                done.report.merged += 1;
            }
            Resolution::Conflict => {
                let stamp = chrono::Local::now().format("%Y-%m-%d %H%M").to_string();
                let taken = |p: &str| remote_paths.contains(p) || self.abs(p).map_or(true, |a| a.exists());
                let copy = conflict_name(rel, &self.device, &stamp, taken);
                // The local version reaches the server under the copy's name before the original is
                // replaced, so it is safe whatever fails afterwards.
                let copy_read = self.write_local(&copy, &ours.bytes, 0)?;
                done.report.changed_local.push(copy.clone());
                self.upload(&copy, copy_read, Precondition::IfNoneMatch, None, None, done).await?;
                self.ensure_local(rel, Some(&ours_hash))?;
                let read = self.write_local(rel, &d.body, remote_mtime)?;
                self.record(rel, remote_etag, fileid, fsutil::hash(&d.body), &read)?;
                done.report.changed_local.push(rel.to_owned());
                done.report.conflicts.push(copy);
            }
        }
        Ok(())
    }
}

/// A local delete plus a new local file with the same content becomes a remote `MOVE`.
fn local_moves(
    bases: &HashMap<String, BaseRow>,
    local: &HashMap<String, LocalFile>,
    remote: &HashMap<String, RemoteFile>,
    claimed: &mut HashSet<String>,
) -> Vec<Work> {
    let mut new_by_hash: HashMap<&str, Vec<&String>> = HashMap::new();
    let mut fresh: Vec<&String> =
        local.keys().filter(|p| !bases.contains_key(*p) && !remote.contains_key(*p)).collect();
    fresh.sort();
    for p in fresh.into_iter().rev() {
        new_by_hash.entry(local[p].hash.as_str()).or_default().push(p);
    }
    let mut gone: Vec<&BaseRow> = bases
        .values()
        .filter(|b| !local.contains_key(&b.path) && remote.get(&b.path).is_some_and(|r| r.etag == b.etag))
        .collect();
    gone.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out = Vec::new();
    for b in gone {
        if let Some(to) = new_by_hash.get_mut(b.hash.as_str()).and_then(|v| v.pop()) {
            claimed.insert(b.path.clone());
            claimed.insert(to.clone());
            out.push(Work::Move { from: b.path.clone(), to: to.clone(), etag: b.etag.clone() });
        }
    }
    out
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
