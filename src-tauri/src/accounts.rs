//! Accounts: settings in config.json, passwords in the OS keychain under the account id.

use std::sync::Arc;
use std::time::Duration;

use bedrock_core::config::{Account, AccountKind};
use bedrock_dav::{Client, nextcloud, webdav};
use tauri::{AppHandle, State};

use crate::error::{Error, Result};
use crate::state::App;

type AppState<'a> = State<'a, Arc<App>>;

const SERVICE: &str = "bedrock";

fn set_secret(account_id: &str, secret: &str) -> Result<()> {
    keyring_core::Entry::new(SERVICE, account_id)?.set_password(secret)?;
    Ok(())
}

fn delete_secret(account_id: &str) {
    if let Ok(e) = keyring_core::Entry::new(SERVICE, account_id) {
        let _ = e.delete_credential();
    }
}

pub fn secret(account: &Account) -> Result<String> {
    Ok(keyring_core::Entry::new(SERVICE, &account.id)?.get_password()?)
}

pub fn client(account: &Account) -> Result<Client> {
    Ok(Client::new(&account.server, &account.user, &secret(account)?)?)
}

pub fn account(app: &App, id: &str) -> Result<Account> {
    app.config().accounts.iter().find(|a| a.id == id).cloned().ok_or_else(|| Error::NotFound(format!("account {id}")))
}

/// Who an account is, for caches that must never mix accounts: server and user.
pub fn identity(account: &Account) -> String {
    format!("{}|{}", account.server.trim_end_matches('/').to_lowercase(), account.user)
}

/// The account that serves calendars, if any.
pub fn calendar_account(app: &App) -> Option<Account> {
    app.config().accounts.iter().find(|a| a.calendars).cloned()
}

/// The WebDAV folder for a path below an account's file root.
pub fn remote_root(account: &Account, path: &str) -> String {
    let path = path.trim_matches('/');
    match account.kind {
        // OpenCloud serves the user's personal space at the same path as Nextcloud.
        AccountKind::Nextcloud | AccountKind::Opencloud => webdav::nextcloud_files_path(&account.user, path),
        AccountKind::Dav if path.is_empty() => account.server.clone(),
        AccountKind::Dav => format!("{}/{}", account.server.trim_end_matches('/'), path),
    }
}

fn save(app: &App, account: Account, secret: &str) -> Result<Account> {
    set_secret(&account.id, secret)?;
    let mut c = app.config();
    if account.calendars {
        // One calendar account at a time: the calendar cache belongs to one server and user.
        for a in c.accounts.iter_mut() {
            a.calendars = false;
        }
    }
    c.accounts.push(account.clone());
    drop(c);
    app.save_config()?;
    Ok(account)
}

fn new_id() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    )
}

/// Nextcloud Login Flow v2: opens the login page in the browser and waits (up to ten minutes) for the grant.
#[tauri::command]
pub async fn account_login(handle: AppHandle, app: AppState<'_>, server: String) -> Result<Account> {
    let account = login(&handle, &app, server).await?;
    crate::cal::rebind(&handle, &app)?;
    Ok(account)
}

async fn login(handle: &AppHandle, app: &App, server: String) -> Result<Account> {
    use tauri_plugin_opener::OpenerExt;
    let server = server.trim().trim_end_matches('/').to_owned();
    let flow = nextcloud::login_start(&server).await?;
    handle.opener().open_url(flow.login_url.clone(), None::<&str>).map_err(|e| Error::Other(e.to_string()))?;
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if let Some(c) = nextcloud::login_poll(&flow).await? {
            let account = Account {
                id: new_id(),
                kind: AccountKind::Nextcloud,
                server: c.server.trim_end_matches('/').to_owned(),
                user: c.login_name,
                calendars: true,
                default_task_list: None,
            };
            return save(app, account, &c.app_password);
        }
    }
    Err(Error::Other("login timed out".into()))
}

/// A plain WebDAV or CalDAV server. The address is checked before the account is kept.
#[tauri::command]
pub async fn account_add_dav(app: AppState<'_>, server: String, user: String, password: String) -> Result<Account> {
    let server = server.trim().to_owned();
    let client = Client::new(&server, &user, &password)?;
    webdav::Folder::new(client, &server)?.propfind("", webdav::Depth::Zero).await?;
    let account =
        Account { id: new_id(), kind: AccountKind::Dav, server, user, calendars: false, default_task_list: None };
    save(&app, account, &password)
}

/// An OpenCloud server, signed in with an app token (Account, App tokens in OpenCloud's web UI) as
/// the password: OpenCloud turns password logins off for clients and has no Nextcloud-style browser
/// login. The personal space is checked before the account is kept.
#[tauri::command]
pub async fn account_add_opencloud(app: AppState<'_>, server: String, user: String, token: String) -> Result<Account> {
    let server = opencloud_base(&server);
    let user = user.trim().to_owned();
    let client = Client::new(&server, &user, &token)?;
    let root = webdav::nextcloud_files_path(&user, "");
    match webdav::Folder::new(client, &root)?.propfind("", webdav::Depth::Zero).await {
        Ok(_) => {}
        Err(bedrock_dav::Error::Unauthorized) => {
            return Err(Error::Unauthorized("OpenCloud refused the user name or app token.".into()));
        }
        Err(e) => return Err(e.into()),
    }
    let account = Account {
        id: new_id(),
        kind: AccountKind::Opencloud,
        server,
        user,
        // Calendars need OpenCloud's optional Radicale add-on; the user turns them on in settings.
        calendars: false,
        default_task_list: None,
    };
    save(&app, account, &token)
}

/// The server root from what the user typed: a pasted web UI link (`…/files/spaces/…`) or DAV URL is
/// cut back to scheme and host, since OpenCloud always lives at the root of its host.
fn opencloud_base(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    match tauri::Url::parse(s) {
        Ok(u) if u.has_host() => u.origin().ascii_serialization(),
        _ => s.to_owned(),
    }
}

#[tauri::command]
pub fn account_update(handle: AppHandle, app: AppState, account: Account) -> Result<()> {
    let mut c = app.config();
    if account.calendars {
        // One calendar account at a time: the calendar cache belongs to one server.
        for a in c.accounts.iter_mut() {
            a.calendars = false;
        }
    }
    if let Some(a) = c.accounts.iter_mut().find(|a| a.id == account.id) {
        *a = account;
    }
    drop(c);
    app.save_config()?;
    crate::cal::rebind(&handle, &app)
}

#[tauri::command]
pub fn account_remove(handle: AppHandle, app: AppState, id: String) -> Result<()> {
    let mut c = app.config();
    c.accounts.retain(|a| a.id != id);
    for d in c.directories.iter_mut() {
        if d.sync.as_ref().is_some_and(|s| s.account == id) {
            d.sync = None;
        }
    }
    drop(c);
    delete_secret(&id);
    app.save_config()?;
    crate::cal::rebind(&handle, &app)
}

/// Folder names below `path` on the account, for choosing a sync target.
#[tauri::command]
pub async fn remote_folders(app: AppState<'_>, account: String, path: String) -> Result<Vec<String>> {
    let account = self::account(&app, &account)?;
    let folder = webdav::Folder::new(client(&account)?, &remote_root(&account, &path))?;
    let mut names: Vec<String> = folder
        .propfind("", webdav::Depth::One)
        .await?
        .into_iter()
        .filter(|e| e.is_dir && !e.path.is_empty() && !e.path.starts_with('.'))
        .map(|e| e.path.trim_end_matches('/').rsplit('/').next().unwrap_or(&e.path).to_owned())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

#[cfg(test)]
mod tests {
    #[test]
    fn opencloud_base_keeps_origin() {
        assert_eq!(super::opencloud_base(" https://cloud.example.com/ "), "https://cloud.example.com");
        assert_eq!(
            super::opencloud_base("https://cloud.example.com/files/spaces/personal/me"),
            "https://cloud.example.com"
        );
        assert_eq!(super::opencloud_base("http://localhost:9200/remote.php/dav/files/me/"), "http://localhost:9200");
    }
}
