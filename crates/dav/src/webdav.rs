//! WebDAV verbs on one remote folder, with the Nextcloud extensions sync relies on.

use quick_xml::Reader;
use quick_xml::events::Event;
use sha1::{Digest, Sha1};

use crate::{Client, Error, Response, Result};

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns">
  <d:prop><d:getetag/><d:getcontentlength/><d:getlastmodified/><d:resourcetype/><oc:fileid/></d:prop>
</d:propfind>"#;

/// One resource from a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the folder root, `/`-separated, no trailing slash; `""` is the root itself.
    pub path: String,
    /// Without quotes or weak prefix.
    pub etag: String,
    /// Nextcloud's stable id (`oc:fileid`), which survives moves.
    pub fileid: Option<String>,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub mtime: i64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Zero,
    One,
}

/// Write precondition. `IfMatch` holds an unquoted ETag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precondition<'a> {
    None,
    IfMatch(&'a str),
    /// Create only; fails with `412` if the resource exists.
    IfNoneMatch,
}

#[derive(Debug, Clone)]
pub struct Download {
    pub body: Vec<u8>,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Written {
    pub etag: Option<String>,
    pub fileid: Option<String>,
}

/// WebDAV files root of a Nextcloud user, `remote.php/dav/files/<user>/<folder>/`. Relative, so it
/// resolves below the client's base URL on servers installed in a subfolder.
pub fn nextcloud_files_path(user: &str, folder: &str) -> String {
    let mut out = format!("remote.php/dav/files/{}/", encode_segment(user));
    for seg in folder.split('/').filter(|s| !s.is_empty()) {
        out.push_str(&encode_segment(seg));
        out.push('/');
    }
    out
}

/// A remote folder addressed by paths relative to it.
#[derive(Clone)]
pub struct Folder {
    client: Client,
    root: url::Url,
}

impl Folder {
    /// `root` is a path below the client's base (see [`nextcloud_files_path`]) or a full folder URL from a
    /// generic server.
    pub fn new(client: Client, root: &str) -> Result<Self> {
        let mut root = client.url(root)?;
        if !root.path().ends_with('/') {
            let p = format!("{}/", root.path());
            root.set_path(&p);
        }
        Ok(Self { client, root })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn root(&self) -> &url::Url {
        &self.root
    }

    /// URL of `rel`; folders get a trailing slash because some servers redirect without it.
    pub fn url(&self, rel: &str, dir: bool) -> String {
        let mut s = self.root.to_string();
        let segs: Vec<String> = rel.split('/').filter(|p| !p.is_empty()).map(encode_segment).collect();
        s.push_str(&segs.join("/"));
        if dir && !segs.is_empty() {
            s.push('/');
        }
        s
    }

    pub async fn propfind(&self, rel: &str, depth: Depth) -> Result<Vec<Entry>> {
        let d = match depth {
            Depth::Zero => "0",
            Depth::One => "1",
        };
        let headers = [("Depth", d), ("Content-Type", "application/xml; charset=utf-8")];
        let res = self.client.request("PROPFIND", &self.url(rel, true), &headers, Some(PROPFIND_BODY.into())).await?;
        if res.status != 207 {
            return Err(Error::Xml(format!("PROPFIND answered {} instead of 207", res.status)));
        }
        parse_multistatus(&res.body, &self.root)
    }

    /// Depth-0 listing of one resource; `None` when it does not exist.
    pub async fn stat(&self, rel: &str) -> Result<Option<Entry>> {
        let headers = [("Depth", "0"), ("Content-Type", "application/xml; charset=utf-8")];
        match self.client.request("PROPFIND", &self.url(rel, false), &headers, Some(PROPFIND_BODY.into())).await {
            Ok(res) => Ok(parse_multistatus(&res.body, &self.root)?.into_iter().next()),
            Err(e) if e.status() == Some(404) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Downloads a file; the body is checked against `OC-Checksum` when the server sends one.
    pub async fn get(&self, rel: &str) -> Result<Download> {
        let res = self.client.request("GET", &self.url(rel, false), &[], None).await?;
        if let Some(sum) = res.header("OC-Checksum")
            && let Some(expected) = sum.split_whitespace().find_map(|s| s.strip_prefix("SHA1:"))
            && !expected.eq_ignore_ascii_case(&sha1_hex(&res.body))
        {
            return Err(Error::Xml(format!("checksum mismatch for {rel}")));
        }
        Ok(Download { etag: etag_header(&res), body: res.body })
    }

    /// Uploads a file, creating missing parent folders. `mtime` is in seconds.
    pub async fn put(&self, rel: &str, body: Vec<u8>, cond: Precondition<'_>, mtime: Option<i64>) -> Result<Written> {
        let first = self.put_once(rel, body.clone(), cond, mtime).await;
        let res = match first {
            // Nextcloud answers 409, other servers 404 or 403, when the parent folder is missing.
            Err(e) if matches!(e.status(), Some(403 | 404 | 409)) && rel.contains('/') => {
                self.mkcol_all(parent(rel)).await?;
                self.put_once(rel, body, cond, mtime).await?
            }
            r => r?,
        };
        Ok(Written { etag: etag_header(&res), fileid: fileid_header(&res) })
    }

    async fn put_once(&self, rel: &str, body: Vec<u8>, cond: Precondition<'_>, mtime: Option<i64>) -> Result<Response> {
        let quoted;
        let mut headers: Vec<(&str, &str)> = Vec::new();
        match cond {
            Precondition::None => {}
            Precondition::IfMatch(etag) => {
                quoted = format!("\"{etag}\"");
                headers.push(("If-Match", &quoted));
            }
            Precondition::IfNoneMatch => headers.push(("If-None-Match", "*")),
        }
        let mtime = mtime.map(|m| m.to_string());
        if let Some(m) = &mtime {
            headers.push(("X-OC-MTime", m));
        }
        let checksum = format!("SHA1:{}", sha1_hex(&body));
        headers.push(("OC-Checksum", &checksum));
        self.client.request("PUT", &self.url(rel, false), &headers, Some(body)).await
    }

    /// Deletes a file or folder. A resource that is already gone counts as deleted.
    pub async fn delete(&self, rel: &str, if_match: Option<&str>) -> Result<()> {
        let quoted = if_match.map(|e| format!("\"{e}\""));
        let headers: Vec<(&str, &str)> = quoted.iter().map(|q| ("If-Match", q.as_str())).collect();
        match self.client.request("DELETE", &self.url(rel, false), &headers, None).await {
            Err(e) if e.status() == Some(404) => Ok(()),
            r => r.map(|_| ()),
        }
    }

    /// Creates a folder and any missing ancestors. Existing folders are fine.
    pub async fn mkcol_all(&self, rel: &str) -> Result<()> {
        if rel.is_empty() {
            return Ok(());
        }
        match self.client.request("MKCOL", &self.url(rel, true), &[], None).await {
            Ok(_) => Ok(()),
            Err(e) if e.status() == Some(405) => Ok(()),
            Err(e) if e.status() == Some(409) && rel.contains('/') => {
                Box::pin(self.mkcol_all(parent(rel))).await?;
                match self.client.request("MKCOL", &self.url(rel, true), &[], None).await {
                    Err(e) if e.status() != Some(405) => Err(e),
                    _ => Ok(()),
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Moves without overwriting; `if_match` guards the source. Returns the new ETag when the server sends it.
    pub async fn mv(&self, from: &str, to: &str, if_match: Option<&str>) -> Result<Option<String>> {
        if to.contains('/') {
            self.mkcol_all(parent(to)).await?;
        }
        let dest = self.url(to, false);
        let quoted = if_match.map(|e| format!("\"{e}\""));
        let mut headers = vec![("Destination", dest.as_str()), ("Overwrite", "F")];
        if let Some(q) = &quoted {
            headers.push(("If-Match", q));
        }
        let res = self.client.request("MOVE", &self.url(from, false), &headers, None).await?;
        Ok(etag_header(&res))
    }
}

fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Strips the weak prefix and quotes so stored ETags compare equal whatever form the server used.
pub fn normalize_etag(raw: &str) -> String {
    let t = raw.trim();
    let t = t.strip_prefix("W/").unwrap_or(t);
    t.trim_matches('"').to_owned()
}

fn etag_header(res: &Response) -> Option<String> {
    res.header("OC-ETag").or_else(|| res.header("ETag")).map(normalize_etag).filter(|e| !e.is_empty())
}

/// `OC-FileId` is the zero-padded `oc:fileid` followed by the instance id.
fn fileid_header(res: &Response) -> Option<String> {
    let digits: String = res.header("OC-FileId")?.chars().take_while(|c| c.is_ascii_digit()).collect();
    let trimmed = digits.trim_start_matches('0');
    (!digits.is_empty()).then(|| if trimmed.is_empty() { "0".to_owned() } else { trimmed.to_owned() })
}

fn encode_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode_segment(seg: &str) -> String {
    let bytes = seg.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Folder-relative path of an href, or `None` when it lies outside the folder.
fn relative_path(root: &url::Url, href: &str) -> Option<String> {
    let url = root.join(href).ok()?;
    let decode = |p: &str| -> Vec<String> { p.split('/').filter(|s| !s.is_empty()).map(decode_segment).collect() };
    let base = decode(root.path());
    let full = decode(url.path());
    full.starts_with(&base).then(|| full[base.len()..].join("/"))
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Href,
    Etag,
    Length,
    Modified,
    FileId,
}

#[derive(Default)]
struct Pending {
    href: String,
    etag: String,
    length: String,
    modified: String,
    fileid: String,
    is_dir: bool,
}

pub(crate) fn parse_multistatus(xml: &[u8], root: &url::Url) -> Result<Vec<Entry>> {
    let text = std::str::from_utf8(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let mut reader = Reader::from_str(text);
    let mut out = Vec::new();
    let mut cur: Option<Pending> = None;
    let mut field: Option<Field> = None;
    loop {
        let ev = reader.read_event().map_err(|e| Error::Xml(e.to_string()))?;
        match ev {
            Event::Start(e) => {
                let name = e.local_name();
                match name.into_inner() {
                    "response" => cur = Some(Pending::default()),
                    "href" => field = Some(Field::Href),
                    "getetag" => field = Some(Field::Etag),
                    "getcontentlength" => field = Some(Field::Length),
                    "getlastmodified" => field = Some(Field::Modified),
                    "fileid" => field = Some(Field::FileId),
                    "collection" => {
                        if let Some(p) = cur.as_mut() {
                            p.is_dir = true;
                        }
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                if e.local_name().into_inner() == "collection"
                    && let Some(p) = cur.as_mut()
                {
                    p.is_dir = true;
                }
            }
            Event::Text(t) => push_text(&mut cur, field, &t.xml10_content()),
            Event::CData(t) => push_text(&mut cur, field, &t.xml10_content()),
            Event::GeneralRef(r) => {
                let resolved = if r.is_char_ref() {
                    r.resolve_char_ref().ok().flatten().map(String::from)
                } else {
                    quick_xml::escape::unescape(&format!("&{};", &*r)).ok().map(|c| c.into_owned())
                };
                if let Some(s) = resolved {
                    push_text(&mut cur, field, &s);
                }
            }
            Event::End(e) => {
                if e.local_name().into_inner() == "response" {
                    if let Some(p) = cur.take()
                        && let Some(entry) = finish(p, root)
                    {
                        out.push(entry);
                    }
                } else {
                    field = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

fn push_text(cur: &mut Option<Pending>, field: Option<Field>, s: &str) {
    let (Some(p), Some(f)) = (cur.as_mut(), field) else { return };
    let target = match f {
        Field::Href => &mut p.href,
        Field::Etag => &mut p.etag,
        Field::Length => &mut p.length,
        Field::Modified => &mut p.modified,
        Field::FileId => &mut p.fileid,
    };
    target.push_str(s);
}

fn finish(p: Pending, root: &url::Url) -> Option<Entry> {
    let path = relative_path(root, p.href.trim())?;
    let fileid = p.fileid.trim();
    Some(Entry {
        path,
        etag: normalize_etag(&p.etag),
        fileid: (!fileid.is_empty()).then(|| fileid.to_owned()),
        size: p.length.trim().parse().unwrap_or(0),
        mtime: chrono::DateTime::parse_from_rfc2822(p.modified.trim()).map(|d| d.timestamp()).unwrap_or(0),
        is_dir: p.is_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns">
 <d:response><d:href>/remote.php/dav/files/u/Notes/</d:href>
  <d:propstat><d:prop><d:getetag>&quot;root1&quot;</d:getetag><d:resourcetype><d:collection/></d:resourcetype><oc:fileid>7</oc:fileid></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
  <d:propstat><d:prop><d:getcontentlength/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat>
 </d:response>
 <d:response><d:href>/remote.php/dav/files/u/Notes/a%20b%26c.md</d:href>
  <d:propstat><d:prop><d:getetag>"e1"</d:getetag><d:getcontentlength>12</d:getcontentlength>
  <d:getlastmodified>Tue, 15 Dec 2026 10:00:00 GMT</d:getlastmodified><d:resourcetype/><oc:fileid>42</oc:fileid></d:prop>
  <d:status>HTTP/1.1 200 OK</d:status></d:propstat>
 </d:response>
 <D:response xmlns:D="DAV:"><D:href>https://cloud.example.com/remote.php/dav/files/u/Notes/sub/</D:href>
  <D:propstat><D:prop><D:getetag>W/"d2"</D:getetag><D:resourcetype><D:collection></D:collection></D:resourcetype></D:prop></D:propstat>
 </D:response>
</d:multistatus>"#;

    #[test]
    fn parses_listing() {
        let root = url::Url::parse("https://cloud.example.com/remote.php/dav/files/u/Notes/").unwrap();
        let entries = parse_multistatus(SAMPLE.as_bytes(), &root).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].path, "");
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].etag, "root1");
        assert_eq!(entries[1].path, "a b&c.md");
        assert_eq!(entries[1].etag, "e1");
        assert_eq!(entries[1].fileid.as_deref(), Some("42"));
        assert_eq!(entries[1].size, 12);
        assert_eq!(entries[1].mtime, 1_797_328_800);
        assert!(!entries[1].is_dir);
        assert_eq!(entries[2].path, "sub");
        assert_eq!(entries[2].etag, "d2");
        assert!(entries[2].is_dir);
    }

    #[test]
    fn urls_encode_segments() {
        let c = Client::new("https://h.example/", "u", "p").unwrap();
        let f = Folder::new(c, &nextcloud_files_path("me@x", "My Notes/sub")).unwrap();
        assert_eq!(f.root().as_str(), "https://h.example/remote.php/dav/files/me@x/My%20Notes/sub/");
        assert_eq!(
            f.url("a b/c#1.md", false),
            "https://h.example/remote.php/dav/files/me@x/My%20Notes/sub/a%20b/c%231.md"
        );
        assert_eq!(f.url("d", true), "https://h.example/remote.php/dav/files/me@x/My%20Notes/sub/d/");
        assert_eq!(
            relative_path(f.root(), "/remote.php/dav/files/me%40x/My%20Notes/sub/a%20b/c%231.md").as_deref(),
            Some("a b/c#1.md")
        );
        assert_eq!(relative_path(f.root(), "/remote.php/dav/files/me@x/Other/x.md"), None);
    }

    #[test]
    fn generic_folder_url() {
        let c = Client::new("https://dav.example/", "u", "p").unwrap();
        let f = Folder::new(c, "https://dav.example/webdav/notes").unwrap();
        assert_eq!(f.url("x.md", false), "https://dav.example/webdav/notes/x.md");
    }

    #[test]
    fn etags_and_checksums() {
        assert_eq!(normalize_etag("W/\"abc\""), "abc");
        assert_eq!(normalize_etag("\"abc\""), "abc");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
}
