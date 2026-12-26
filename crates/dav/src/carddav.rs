//! CardDAV (RFC 6352). Collection sync, ETag listing and DELETE are plain WebDAV and shared with CalDAV.

use quick_xml::escape::escape;

pub use crate::caldav::{Changes, Write, delete, etags, sync_collection};
use crate::caldav::{DAV, XML, parse, path, principal, propfind, propfind_body, responses};
use crate::{Client, Error, Result};

const CARD: &str = "urn:ietf:params:xml:ns:carddav";
const CS: &str = "http://calendarserver.org/ns/";

/// An address book under the address book home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressBook {
    pub href: String,
    pub name: Option<String>,
    pub sync_token: Option<String>,
    pub ctag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub href: String,
    pub etag: String,
    pub vcf: String,
}

/// Principal, then address book home.
pub async fn addressbook_home(client: &Client) -> Result<String> {
    let principal = principal(client, ".well-known/carddav").await?;
    let res = propfind(client, &principal, "0", &propfind_body(&[(CARD, "addressbook-home-set")])).await?;
    res.iter()
        .find_map(|r| r.prop(CARD, "addressbook-home-set")?.child(DAV, "href"))
        .map(|h| path(&h.text))
        .ok_or_else(|| Error::Xml("no addressbook-home-set".into()))
}

/// Address books in the home with their metadata.
pub async fn address_books(client: &Client, home: &str) -> Result<Vec<AddressBook>> {
    let body = propfind_body(&[(DAV, "resourcetype"), (DAV, "displayname"), (DAV, "sync-token"), (CS, "getctag")]);
    let res = propfind(client, home, "1", &body).await?;
    Ok(res
        .into_iter()
        .filter(|r| r.prop(DAV, "resourcetype").is_some_and(|t| t.child(CARD, "addressbook").is_some()))
        .map(|r| AddressBook {
            name: r.text(DAV, "displayname"),
            sync_token: r.text(DAV, "sync-token"),
            ctag: r.text(CS, "getctag"),
            href: r.href,
        })
        .collect())
}

/// Fetches cards of one address book in a single `addressbook-multiget` report.
pub async fn multiget(client: &Client, book: &str, hrefs: &[String]) -> Result<Vec<Card>> {
    if hrefs.is_empty() {
        return Ok(Vec::new());
    }
    let mut body = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><c:addressbook-multiget xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav"><d:prop><d:getetag/><c:address-data/></d:prop>"#,
    );
    for h in hrefs {
        body.push_str(&format!("<d:href>{}</d:href>", escape(h.as_str())));
    }
    body.push_str("</c:addressbook-multiget>");
    let res = client.request("REPORT", book, &[("Depth", "1"), ("Content-Type", XML)], Some(body.into_bytes())).await?;
    let root = parse(&res.body)?;
    let ms = root.child(DAV, "multistatus").ok_or_else(|| Error::Xml("no multistatus".into()))?;
    Ok(responses(ms)
        .into_iter()
        .filter_map(|r| {
            let vcf = r.prop(CARD, "address-data")?.text.clone();
            Some(Card { etag: r.text(DAV, "getetag")?, vcf, href: r.href })
        })
        .collect())
}

/// `None` when the card does not exist.
pub async fn get(client: &Client, href: &str) -> Result<Option<Card>> {
    match client.request("GET", href, &[], None).await {
        Ok(res) => Ok(Some(Card {
            href: href.to_owned(),
            etag: res.header("ETag").unwrap_or_default().to_owned(),
            vcf: String::from_utf8_lossy(&res.body).into_owned(),
        })),
        Err(Error::Status { status: 404 | 410, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Returns the new ETag when the server sends one; servers omit it when they altered the data.
pub async fn put(client: &Client, href: &str, vcf: &str, cond: Write<'_>) -> Result<Option<String>> {
    let pre = match cond {
        Write::IfMatch(etag) => ("If-Match", etag),
        Write::IfNoneMatch => ("If-None-Match", "*"),
    };
    let headers = [("Content-Type", "text/vcard; charset=utf-8"), pre];
    let res = client.request("PUT", href, &headers, Some(vcf.as_bytes().to_vec())).await?;
    Ok(res.header("ETag").map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_address_books_and_cards() {
        let xml = br#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:card="urn:ietf:params:xml:ns:carddav">
 <d:response><d:href>/ab/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
 <d:response><d:href>/ab/contacts/</d:href><d:propstat><d:prop><d:displayname>Contacts</d:displayname><d:resourcetype><d:collection/><card:addressbook/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
 <d:response><d:href>/ab/contacts/a.vcf</d:href><d:propstat><d:prop><d:getetag>"2"</d:getetag><card:address-data>BEGIN:VCARD&#13;
FN:A&#13;
END:VCARD&#13;
</card:address-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
</d:multistatus>"#;
        let root = parse(xml).unwrap();
        let rs = responses(root.child(DAV, "multistatus").unwrap());
        let books: Vec<&str> = rs
            .iter()
            .filter(|r| r.prop(DAV, "resourcetype").is_some_and(|t| t.child(CARD, "addressbook").is_some()))
            .map(|r| r.href.as_str())
            .collect();
        assert_eq!(books, ["/ab/contacts/"]);
        assert_eq!(rs[2].prop(CARD, "address-data").unwrap().text, "BEGIN:VCARD\r\nFN:A\r\nEND:VCARD\r\n");
    }
}
