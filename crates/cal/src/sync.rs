//! Push the pending queues, then pull server changes, for calendars and address books alike.

use std::collections::{HashMap, HashSet};

use bedrock_dav::caldav::{self, Write};
use bedrock_dav::carddav;
use bedrock_dav::{Client, Error as DavError};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::content::Document;
use crate::model::{self, Change};
use crate::store::{Fetched, Kind, Pending, Store};
use crate::vcard::{self, ContactField};
use crate::{Error, Result};

/// Items per multiget request.
const MULTIGET_BATCH: usize = 100;
/// Attempts to land one push against concurrent server edits.
const PUT_ATTEMPTS: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Report {
    pub pushed: u32,
    /// Objects fetched or removed because of server changes.
    pub pulled: u32,
    /// Pushes that met a newer server copy and were reapplied onto it.
    pub conflicts: u32,
}

/// A queued field edit, replayed onto a newer server copy after `412`.
enum Edit {
    Calendar(Change),
    Contact(Vec<ContactField>),
}

impl Edit {
    fn parse(kind: Kind, payload: &str) -> serde_json::Result<Self> {
        Ok(match kind {
            Kind::Calendar => Edit::Calendar(serde_json::from_str(payload)?),
            Kind::Contacts => Edit::Contact(serde_json::from_str(payload)?),
        })
    }

    fn apply(&self, doc: &mut Document) -> Result<()> {
        match self {
            Edit::Calendar(c) => model::apply(doc, c, Utc::now()),
            Edit::Contact(f) => vcard::apply(doc, f, Utc::now()),
        }
    }
}

/// A collection on the server with its change markers.
struct Remote<'a> {
    href: &'a str,
    sync_token: Option<&'a str>,
    ctag: Option<&'a str>,
}

async fn dav_get(client: &Client, kind: Kind, href: &str) -> Result<Option<Fetched>> {
    Ok(match kind {
        Kind::Calendar => caldav::get(client, href).await?.map(|o| Fetched { href: o.href, etag: o.etag, text: o.ics }),
        Kind::Contacts => {
            carddav::get(client, href).await?.map(|c| Fetched { href: c.href, etag: c.etag, text: c.vcf })
        }
    })
}

async fn dav_put(client: &Client, kind: Kind, href: &str, text: &str, cond: Write<'_>) -> Result<Option<String>> {
    Ok(match kind {
        Kind::Calendar => caldav::put(client, href, text, cond).await?,
        Kind::Contacts => carddav::put(client, href, text, cond).await?,
    })
}

async fn multiget(client: &Client, kind: Kind, collection: &str, hrefs: &[String]) -> Result<Vec<Fetched>> {
    Ok(match kind {
        Kind::Calendar => caldav::multiget(client, collection, hrefs)
            .await?
            .into_iter()
            .map(|o| Fetched { href: o.href, etag: o.etag, text: o.ics })
            .collect(),
        Kind::Contacts => carddav::multiget(client, collection, hrefs)
            .await?
            .into_iter()
            .map(|c| Fetched { href: c.href, etag: c.etag, text: c.vcf })
            .collect(),
    })
}

impl Store {
    /// Syncs calendars, then address books; a run started while another is going waits for it.
    /// Offline, the first request fails, the error is returned and the queues stay intact.
    pub async fn sync(&self, client: &Client) -> Result<Report> {
        let _one_at_a_time = self.sync_lock.lock().await;
        let mut report = Report::default();
        self.push(client, Kind::Calendar, &mut report).await?;
        self.push(client, Kind::Contacts, &mut report).await?;
        self.pull_calendars(client, &mut report).await?;
        self.pull_contacts(client, &mut report).await?;
        Ok(report)
    }

    async fn push(&self, client: &Client, kind: Kind, report: &mut Report) -> Result<()> {
        let pending = self.pending(kind)?;
        let mut hrefs: Vec<&str> = Vec::new();
        for p in &pending {
            if !hrefs.contains(&p.href.as_str()) {
                hrefs.push(&p.href);
            }
        }
        for href in hrefs {
            let rows: Vec<&Pending> = pending.iter().filter(|p| p.href == href).collect();
            let ids: Vec<i64> = rows.iter().map(|p| p.id).collect();
            if let Some(del) = rows.iter().find(|p| p.op == "delete") {
                match caldav::delete(client, href, del.payload.as_deref()).await {
                    // Changed on the server since: the local delete still wins.
                    Err(DavError::PreconditionFailed(_)) => {
                        report.conflicts += 1;
                        if let Some(current) = dav_get(client, kind, href).await? {
                            caldav::delete(client, href, Some(&current.etag)).await?;
                        }
                    }
                    other => other?,
                }
                self.pushed(kind, href, &ids, None)?;
                report.pushed += 1;
                continue;
            }
            let Some((_, obj)) = self.object(kind, href)? else {
                self.pushed(kind, href, &ids, None)?;
                continue;
            };
            let creating = obj.etag.is_none() || rows.iter().any(|p| p.op == "create");
            let edits = rows
                .iter()
                .filter(|p| p.op == "update")
                .map(|p| Edit::parse(kind, p.payload.as_deref().unwrap_or_default()))
                .collect::<serde_json::Result<Vec<Edit>>>()?;
            let (etag, replay) = if creating { (None, None) } else { (obj.etag.clone(), Some(edits.as_slice())) };
            let (etag, text) = self.put(client, kind, href, obj.text, etag, replay, report).await?;
            self.pushed(kind, href, &ids, Some((&etag, &text)))?;
            report.pushed += 1;
        }
        Ok(())
    }

    /// PUT with a precondition. On `412` the server copy is fetched and the queued field edits
    /// are replayed onto it, so a concurrent edit to another field survives. A create (`replay`
    /// `None`) that meets an existing copy, its own earlier upload whose response was lost, overwrites it.
    #[allow(clippy::too_many_arguments)]
    async fn put(
        &self,
        client: &Client,
        kind: Kind,
        href: &str,
        mut text: String,
        mut etag: Option<String>,
        replay: Option<&[Edit]>,
        report: &mut Report,
    ) -> Result<(String, String)> {
        for _ in 0..PUT_ATTEMPTS {
            let cond = etag.as_deref().map_or(Write::IfNoneMatch, Write::IfMatch);
            match dav_put(client, kind, href, &text, cond).await {
                Ok(Some(new)) => return Ok((new, text)),
                // The server rewrote the item; keep its version.
                Ok(None) => {
                    let obj = dav_get(client, kind, href).await?.ok_or_else(|| Error::NotFound(href.to_owned()))?;
                    return Ok((obj.etag, obj.text));
                }
                Err(Error::Dav(DavError::PreconditionFailed(_))) => {
                    report.conflicts += 1;
                    // Gone on the server: the local copy is recreated rather than lost.
                    let Some(remote) = dav_get(client, kind, href).await? else {
                        etag = None;
                        continue;
                    };
                    if let Some(edits) = replay {
                        let mut doc = Document::parse(&remote.text);
                        for edit in edits {
                            // An edit that no longer applies (its component vanished) is dropped.
                            let _ = edit.apply(&mut doc);
                        }
                        text = doc.serialize();
                    }
                    etag = Some(remote.etag);
                }
                Err(e) => return Err(e),
            }
        }
        Err(DavError::PreconditionFailed(href.to_owned()).into())
    }

    async fn pull_calendars(&self, client: &Client, report: &mut Report) -> Result<()> {
        let home = match self.setting("home")? {
            Some(h) => h,
            None => self.discover_calendars(client).await?,
        };
        let remote = match caldav::calendars(client, &home).await {
            Err(DavError::Status { status: 404, .. }) => {
                caldav::calendars(client, &self.discover_calendars(client).await?).await?
            }
            other => other?,
        };
        self.set_calendars(&remote)?;
        let relevant = remote
            .iter()
            .filter(|c| c.components.is_empty() || c.components.iter().any(|x| x == "VTODO" || x == "VEVENT"));
        for col in relevant {
            let r = Remote { href: &col.href, sync_token: col.sync_token.as_deref(), ctag: col.ctag.as_deref() };
            self.pull_collection(client, Kind::Calendar, r, report).await?;
        }
        Ok(())
    }

    /// A server without CardDAV (no address book home) has no contacts; that is not an error.
    async fn pull_contacts(&self, client: &Client, report: &mut Report) -> Result<()> {
        let home = match self.setting("card_home")? {
            Some(h) => h,
            None => match self.discover_books(client).await {
                Err(Error::Dav(DavError::Xml(_) | DavError::Status { status: 404 | 405 | 501, .. })) => {
                    return Ok(());
                }
                other => other?,
            },
        };
        let remote = match carddav::address_books(client, &home).await {
            Err(DavError::Status { status: 404, .. }) => {
                carddav::address_books(client, &self.discover_books(client).await?).await?
            }
            other => other?,
        };
        self.set_books(&remote)?;
        for book in &remote {
            let r = Remote { href: &book.href, sync_token: book.sync_token.as_deref(), ctag: book.ctag.as_deref() };
            self.pull_collection(client, Kind::Contacts, r, report).await?;
        }
        Ok(())
    }

    /// `sync-collection` with the stored token, else an ETag listing; then multiget of what changed.
    async fn pull_collection(&self, client: &Client, kind: Kind, col: Remote<'_>, report: &mut Report) -> Result<()> {
        let (token, ctag) = self.sync_state(kind, col.href)?;
        let unchanged = match (col.ctag, col.sync_token) {
            (Some(c), _) => ctag.as_deref() == Some(c),
            (None, Some(t)) => token.as_deref() == Some(t),
            (None, None) => false,
        };
        if unchanged {
            return Ok(());
        }
        let (changed, mut deleted, full, new_token) =
            match caldav::sync_collection(client, col.href, token.as_deref()).await {
                Ok(c) => (c.changed, c.deleted, c.full, Some(c.token).filter(|t| !t.is_empty())),
                // No sync-collection support: compare every ETag instead.
                Err(DavError::Status { .. } | DavError::Xml(_)) => {
                    (caldav::etags(client, col.href).await?, Vec::new(), true, None)
                }
                Err(e) => return Err(e.into()),
            };
        let known: HashMap<String, String> = self.etags(kind, col.href)?.into_iter().collect();
        if full {
            let listed: HashSet<&str> = changed.iter().map(|(h, _)| h.as_str()).collect();
            deleted.extend(known.keys().filter(|h| !listed.contains(h.as_str())).cloned());
        }
        let fetch: Vec<String> = changed.into_iter().filter(|(h, e)| known.get(h) != Some(e)).map(|(h, _)| h).collect();
        let mut items = Vec::new();
        for chunk in fetch.chunks(MULTIGET_BATCH) {
            items.extend(multiget(client, kind, col.href, chunk).await?);
        }
        report.pulled += self.pulled(kind, col.href, &items, &deleted)? as u32;
        self.set_sync_state(kind, col.href, new_token.as_deref(), col.ctag)?;
        Ok(())
    }

    async fn discover_calendars(&self, client: &Client) -> Result<String> {
        let home = caldav::calendar_home(client).await?;
        self.set_setting("home", &home)?;
        Ok(home)
    }

    async fn discover_books(&self, client: &Client) -> Result<String> {
        let home = carddav::addressbook_home(client).await?;
        self.set_setting("card_home", &home)?;
        Ok(home)
    }
}
