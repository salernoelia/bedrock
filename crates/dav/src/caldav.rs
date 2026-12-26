//! CalDAV (RFC 4791) and collection sync (RFC 6578).

use quick_xml::escape::{escape, resolve_predefined_entity};
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::{NsReader, XmlVersion};

use crate::{Client, Error, Result};

pub(crate) const DAV: &str = "DAV:";
const CAL: &str = "urn:ietf:params:xml:ns:caldav";
const APPLE: &str = "http://apple.com/ns/ical/";
const CS: &str = "http://calendarserver.org/ns/";
pub(crate) const XML: &str = "application/xml; charset=utf-8";

/// A calendar collection under the calendar home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub href: String,
    pub name: Option<String>,
    pub color: Option<String>,
    /// Supported component names, e.g. `VEVENT`, `VTODO`.
    pub components: Vec<String>,
    pub sync_token: Option<String>,
    pub ctag: Option<String>,
}

/// Result of a `sync-collection` report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// `(href, etag)` of new or changed members.
    pub changed: Vec<(String, String)>,
    pub deleted: Vec<String>,
    pub token: String,
    /// The stored token was rejected and this is a full listing: members not in `changed` are gone.
    pub full: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub href: String,
    pub etag: String,
    pub ics: String,
}

/// Write precondition for `put`.
#[derive(Debug, Clone, Copy)]
pub enum Write<'a> {
    IfMatch(&'a str),
    IfNoneMatch,
}

/// Principal, then calendar home.
pub async fn calendar_home(client: &Client) -> Result<String> {
    let principal = principal(client, ".well-known/caldav").await?;
    let res = propfind(client, &principal, "0", &propfind_body(&[(CAL, "calendar-home-set")])).await?;
    res.iter()
        .find_map(|r| r.prop(CAL, "calendar-home-set")?.child(DAV, "href"))
        .map(|h| path(&h.text))
        .ok_or_else(|| Error::Xml("no calendar-home-set".into()))
}

/// The current user's principal. Nextcloud's DAV root is tried first, then the well-known URL
/// and the configured base for other servers.
pub(crate) async fn principal(client: &Client, well_known: &str) -> Result<String> {
    let body = propfind_body(&[(DAV, "current-user-principal")]);
    for start in ["remote.php/dav/", well_known, ""] {
        let Ok(res) = propfind(client, start, "0", &body).await else { continue };
        if let Some(p) =
            res.iter().find_map(|r| r.prop(DAV, "current-user-principal")?.child(DAV, "href")).map(|h| path(&h.text))
        {
            return Ok(p);
        }
    }
    Err(Error::Xml("no current-user-principal".into()))
}

/// Calendar collections in the home with their metadata.
pub async fn calendars(client: &Client, home: &str) -> Result<Vec<Collection>> {
    let body = propfind_body(&[
        (DAV, "resourcetype"),
        (DAV, "displayname"),
        (APPLE, "calendar-color"),
        (CAL, "supported-calendar-component-set"),
        (DAV, "sync-token"),
        (CS, "getctag"),
    ]);
    let res = propfind(client, home, "1", &body).await?;
    Ok(res
        .into_iter()
        .filter(|r| r.prop(DAV, "resourcetype").is_some_and(|t| t.child(CAL, "calendar").is_some()))
        .map(|r| Collection {
            name: r.text(DAV, "displayname"),
            color: r.text(APPLE, "calendar-color"),
            components: r
                .prop(CAL, "supported-calendar-component-set")
                .map(|s| s.children(CAL, "comp").filter_map(|c| c.attr("name")).collect())
                .unwrap_or_default(),
            sync_token: r.text(DAV, "sync-token"),
            ctag: r.text(CS, "getctag"),
            href: r.href,
        })
        .collect())
}

/// Changes since `token`. A rejected token (RFC 6578 `valid-sync-token`) falls back to a full listing.
pub async fn sync_collection(client: &Client, href: &str, token: Option<&str>) -> Result<Changes> {
    match token.filter(|t| !t.is_empty()) {
        Some(t) => match sync_report(client, href, t).await {
            Err(Error::Status { status: 400 | 403 | 409 | 410 | 412, .. } | Error::PreconditionFailed(_)) => {
                sync_report(client, href, "").await
            }
            other => other,
        },
        None => sync_report(client, href, "").await,
    }
}

async fn sync_report(client: &Client, href: &str, token: &str) -> Result<Changes> {
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><d:sync-collection xmlns:d="DAV:"><d:sync-token>{}</d:sync-token><d:sync-level>1</d:sync-level><d:prop><d:getetag/></d:prop></d:sync-collection>"#,
        escape(token)
    );
    let res = client.request("REPORT", href, &[("Depth", "1"), ("Content-Type", XML)], Some(body.into_bytes())).await?;
    let root = parse(&res.body)?;
    let ms = root.child(DAV, "multistatus").ok_or_else(|| Error::Xml("no multistatus".into()))?;
    let mut changes = Changes {
        changed: Vec::new(),
        deleted: Vec::new(),
        token: ms.child(DAV, "sync-token").map(|t| t.text.trim().to_owned()).unwrap_or_default(),
        full: token.is_empty(),
    };
    for r in responses(ms).into_iter().filter(|r| !same_path(&r.href, href)) {
        match r.text(DAV, "getetag") {
            Some(etag) => changes.changed.push((r.href, etag)),
            None => changes.deleted.push(r.href),
        }
    }
    Ok(changes)
}

/// `(href, etag)` of every member, for servers without `sync-collection`.
pub async fn etags(client: &Client, href: &str) -> Result<Vec<(String, String)>> {
    let res = propfind(client, href, "1", &propfind_body(&[(DAV, "getetag"), (DAV, "resourcetype")])).await?;
    Ok(res
        .into_iter()
        .filter(|r| !same_path(&r.href, href) && r.prop(DAV, "resourcetype").is_none_or(|t| t.children.is_empty()))
        .filter_map(|r| {
            let etag = r.text(DAV, "getetag")?;
            Some((r.href, etag))
        })
        .collect())
}

/// Fetches objects of one calendar in a single `calendar-multiget` report.
pub async fn multiget(client: &Client, calendar: &str, hrefs: &[String]) -> Result<Vec<Object>> {
    if hrefs.is_empty() {
        return Ok(Vec::new());
    }
    let mut body = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-multiget xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/><c:calendar-data/></d:prop>"#,
    );
    for h in hrefs {
        body.push_str(&format!("<d:href>{}</d:href>", escape(h.as_str())));
    }
    body.push_str("</c:calendar-multiget>");
    let res =
        client.request("REPORT", calendar, &[("Depth", "1"), ("Content-Type", XML)], Some(body.into_bytes())).await?;
    let root = parse(&res.body)?;
    let ms = root.child(DAV, "multistatus").ok_or_else(|| Error::Xml("no multistatus".into()))?;
    Ok(responses(ms)
        .into_iter()
        .filter_map(|r| {
            let ics = r.prop(CAL, "calendar-data")?.text.clone();
            Some(Object { etag: r.text(DAV, "getetag")?, ics, href: r.href })
        })
        .collect())
}

/// `None` when the object does not exist.
pub async fn get(client: &Client, href: &str) -> Result<Option<Object>> {
    match client.request("GET", href, &[], None).await {
        Ok(res) => Ok(Some(Object {
            href: href.to_owned(),
            etag: res.header("ETag").unwrap_or_default().to_owned(),
            ics: String::from_utf8_lossy(&res.body).into_owned(),
        })),
        Err(Error::Status { status: 404 | 410, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Returns the new ETag when the server sends one; servers omit it when they altered the data.
pub async fn put(client: &Client, href: &str, ics: &str, cond: Write<'_>) -> Result<Option<String>> {
    let pre = match cond {
        Write::IfMatch(etag) => ("If-Match", etag),
        Write::IfNoneMatch => ("If-None-Match", "*"),
    };
    let headers = [("Content-Type", "text/calendar; charset=utf-8"), pre];
    let res = client.request("PUT", href, &headers, Some(ics.as_bytes().to_vec())).await?;
    Ok(res.header("ETag").map(str::to_owned))
}

/// Deletes an object or collection; an already missing one counts as deleted.
pub async fn delete(client: &Client, href: &str, etag: Option<&str>) -> Result<()> {
    let headers: Vec<(&str, &str)> = etag.map(|e| ("If-Match", e)).into_iter().collect();
    match client.request("DELETE", href, &headers, None).await {
        Ok(_) | Err(Error::Status { status: 404 | 410, .. }) => Ok(()),
        Err(e) => Err(e),
    }
}

pub async fn mkcalendar(client: &Client, href: &str, name: &str, components: &[&str]) -> Result<()> {
    let comps: String = components.iter().map(|c| format!(r#"<c:comp name="{}"/>"#, escape(*c))).collect();
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><c:mkcalendar xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:set><d:prop><d:displayname>{}</d:displayname><c:supported-calendar-component-set>{comps}</c:supported-calendar-component-set></d:prop></d:set></c:mkcalendar>"#,
        escape(name)
    );
    client.request("MKCALENDAR", href, &[("Content-Type", XML)], Some(body.into_bytes())).await?;
    Ok(())
}

pub(crate) fn propfind_body(props: &[(&str, &str)]) -> String {
    let mut body = String::from(r#"<?xml version="1.0" encoding="utf-8"?><propfind xmlns="DAV:"><prop>"#);
    for (ns, name) in props {
        body.push_str(&format!(r#"<{name} xmlns="{ns}"/>"#));
    }
    body.push_str("</prop></propfind>");
    body
}

pub(crate) async fn propfind(client: &Client, href: &str, depth: &str, body: &str) -> Result<Vec<Response>> {
    let headers = [("Depth", depth), ("Content-Type", XML)];
    let res = client.request("PROPFIND", href, &headers, Some(body.as_bytes().to_vec())).await?;
    let root = parse(&res.body)?;
    let ms = root.child(DAV, "multistatus").ok_or_else(|| Error::Xml("no multistatus".into()))?;
    Ok(responses(ms))
}

/// Hrefs are kept as server paths; absolute URLs are reduced to their path.
pub(crate) fn path(href: &str) -> String {
    let href = href.trim();
    match url::Url::parse(href) {
        Ok(u) => u.path().to_owned(),
        Err(_) => href.to_owned(),
    }
}

pub(crate) fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// One `<response>` with the properties of its 2xx propstats.
pub(crate) struct Response {
    pub(crate) href: String,
    pub(crate) props: Vec<Node>,
}

impl Response {
    pub(crate) fn prop(&self, ns: &str, name: &str) -> Option<&Node> {
        self.props.iter().find(|p| p.ns == ns && p.name == name)
    }

    pub(crate) fn text(&self, ns: &str, name: &str) -> Option<String> {
        self.prop(ns, name).map(|p| p.text.trim().to_owned()).filter(|t| !t.is_empty())
    }
}

pub(crate) fn responses(ms: &Node) -> Vec<Response> {
    ms.children(DAV, "response")
        .filter_map(|r| {
            let href = path(&r.child(DAV, "href")?.text);
            let props = r
                .children(DAV, "propstat")
                .filter(|ps| {
                    ps.child(DAV, "status")
                        .is_none_or(|s| s.text.split_whitespace().nth(1).is_some_and(|c| c.starts_with('2')))
                })
                .filter_map(|ps| ps.child(DAV, "prop"))
                .flat_map(|p| p.children.iter().cloned())
                .collect();
            Some(Response { href, props })
        })
        .collect()
}

/// A minimal namespace-resolved element tree; DAV responses are small enough to hold in memory.
#[derive(Debug, Clone, Default)]
pub(crate) struct Node {
    ns: String,
    name: String,
    attrs: Vec<(String, String)>,
    pub(crate) text: String,
    children: Vec<Node>,
}

impl Node {
    pub(crate) fn child(&self, ns: &str, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.ns == ns && c.name == name)
    }

    fn children<'a>(&'a self, ns: &'a str, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.ns == ns && c.name == name)
    }

    fn attr(&self, name: &str) -> Option<String> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }
}

pub(crate) fn parse(body: &[u8]) -> Result<Node> {
    let text = std::str::from_utf8(body).map_err(|e| Error::Xml(e.to_string()))?;
    let mut reader = NsReader::from_str(text);
    let mut stack = vec![Node::default()];
    loop {
        let (ns, event) = reader.read_resolved_event().map_err(|e| Error::Xml(e.to_string()))?;
        let ns = match ns {
            ResolveResult::Bound(n) => n.as_ref().to_owned(),
            _ => String::new(),
        };
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let attrs = e
                    .attributes()
                    .flatten()
                    .map(|a| {
                        let key = a.key.local_name().as_ref().to_owned();
                        let value =
                            a.normalized_value(XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default();
                        (key, value)
                    })
                    .collect();
                let node = Node { ns, name: e.local_name().as_ref().to_owned(), attrs, ..Node::default() };
                if empty {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    }
                } else {
                    stack.push(node);
                }
            }
            Event::End(_) => {
                if stack.len() > 1
                    && let Some(node) = stack.pop()
                    && let Some(parent) = stack.last_mut()
                {
                    parent.children.push(node);
                }
            }
            // Raw text keeps CR LF inside calendar data; XML end-of-line normalisation would drop the CR.
            Event::Text(t) => push_text(&mut stack, &t.into_inner()),
            Event::CData(t) => push_text(&mut stack, &t.into_inner()),
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref().map_err(|e| Error::Xml(e.to_string()))? {
                    Some(c) => c.to_string(),
                    None => resolve_predefined_entity(&r).unwrap_or_default().to_owned(),
                };
                push_text(&mut stack, &resolved);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    while stack.len() > 1 {
        if let Some(node) = stack.pop()
            && let Some(parent) = stack.last_mut()
        {
            parent.children.push(node);
        }
    }
    stack.pop().ok_or_else(|| Error::Xml("empty document".into()))
}

fn push_text(stack: &mut [Node], text: &str) {
    if let Some(node) = stack.last_mut() {
        node.text.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sync_response() {
        let xml = br#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav">
 <d:response><d:href>/cal/a.ics</d:href><d:propstat><d:prop><d:getetag>"1"</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
 <d:response><d:href>https://h.example/cal/b%20c.ics</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>
 <d:response><d:href>/cal/c.ics</d:href><d:propstat><d:prop><cal:calendar-data>BEGIN:VCALENDAR&#13;
X:a &amp; b&#13;
END:VCALENDAR</cal:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><d:getetag/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>
 <d:sync-token>http://sabre.io/ns/sync/5</d:sync-token>
</d:multistatus>"#;
        let root = parse(xml).unwrap();
        let ms = root.child(DAV, "multistatus").unwrap();
        let rs = responses(ms);
        assert_eq!(rs.len(), 3);
        assert_eq!(rs[0].text(DAV, "getetag").as_deref(), Some("\"1\""));
        assert_eq!(rs[1].href, "/cal/b%20c.ics");
        assert!(rs[1].props.is_empty());
        assert_eq!(rs[2].prop(CAL, "calendar-data").unwrap().text, "BEGIN:VCALENDAR\r\nX:a & b\r\nEND:VCALENDAR");
        assert!(rs[2].text(DAV, "getetag").is_none());
        assert_eq!(ms.child(DAV, "sync-token").unwrap().text, "http://sabre.io/ns/sync/5");
    }

    #[test]
    fn parses_component_set() {
        let xml = br#"<multistatus xmlns="DAV:"><response><href>/c/</href><propstat><prop>
<resourcetype><collection/><calendar xmlns="urn:ietf:params:xml:ns:caldav"/></resourcetype>
<x:supported-calendar-component-set xmlns:x="urn:ietf:params:xml:ns:caldav"><x:comp name="VTODO"/></x:supported-calendar-component-set>
</prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#;
        let root = parse(xml).unwrap();
        let rs = responses(root.child(DAV, "multistatus").unwrap());
        let set = rs[0].prop(CAL, "supported-calendar-component-set").unwrap();
        assert_eq!(set.children(CAL, "comp").filter_map(|c| c.attr("name")).collect::<Vec<_>>(), ["VTODO"]);
        assert!(rs[0].prop(DAV, "resourcetype").unwrap().child(CAL, "calendar").is_some());
    }
}
