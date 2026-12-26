//! Nextcloud account setup: Login Flow v2 and server capabilities.

use std::time::Duration;

use serde::Deserialize;

use crate::{Client, Error, Result};

/// A started login: the user opens `login_url` in a browser while the app polls.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LoginFlow {
    pub login_url: String,
    pub poll_endpoint: String,
    pub poll_token: String,
}

/// The result of a granted login; `app_password` belongs in the keychain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    pub server: String,
    pub login_name: String,
    pub app_password: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Capabilities {
    pub version: Option<String>,
    /// `wss://…` endpoint of the `notify_push` app, when installed.
    pub push_websocket: Option<String>,
    /// OpenCloud's server-sent events stream (`core.support_sse`), see [`crate::opencloud`].
    pub sse: bool,
}

// Login requests carry no credentials, so they use their own client instead of `Client`.
fn anonymous() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        // Nextcloud shows this name on the grant page and in the user's device list.
        .user_agent("Bedrock")
        .build()?)
}

fn check(res: &reqwest::Response, method: &str) -> Result<()> {
    let status = res.status().as_u16();
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(Error::Status { status, method: method.to_owned(), url: res.url().to_string() })
    }
}

/// Starts Login Flow v2 on `server` (the Nextcloud base URL).
pub async fn login_start(server: &str) -> Result<LoginFlow> {
    #[derive(Deserialize)]
    struct Poll {
        token: String,
        endpoint: String,
    }
    #[derive(Deserialize)]
    struct Start {
        poll: Poll,
        login: String,
    }
    let url = url::Url::parse(server)?.join("index.php/login/v2")?;
    let res = anonymous()?.post(url).send().await?;
    check(&res, "POST")?;
    let start: Start = serde_json::from_slice(&res.bytes().await?).map_err(|e| Error::Xml(e.to_string()))?;
    Ok(LoginFlow { login_url: start.login, poll_endpoint: start.poll.endpoint, poll_token: start.poll.token })
}

/// Polls once. `None` while the user has not granted access yet.
pub async fn login_poll(flow: &LoginFlow) -> Result<Option<Credentials>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Granted {
        server: String,
        login_name: String,
        app_password: String,
    }
    let body = url::form_urlencoded::Serializer::new(String::new()).append_pair("token", &flow.poll_token).finish();
    let res = anonymous()?
        .post(&flow.poll_endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await?;
    if res.status().as_u16() == 404 {
        return Ok(None);
    }
    check(&res, "POST")?;
    let g: Granted = serde_json::from_slice(&res.bytes().await?).map_err(|e| Error::Xml(e.to_string()))?;
    Ok(Some(Credentials { server: g.server, login_name: g.login_name, app_password: g.app_password }))
}

pub async fn capabilities(client: &Client) -> Result<Capabilities> {
    let res =
        client.request("GET", "ocs/v2.php/cloud/capabilities?format=json", &[("OCS-APIRequest", "true")], None).await?;
    parse_capabilities(&res.body)
}

fn parse_capabilities(body: &[u8]) -> Result<Capabilities> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| Error::Xml(e.to_string()))?;
    let data = &v["ocs"]["data"];
    let text = |v: &serde_json::Value| v.as_str().map(str::to_owned);
    Ok(Capabilities {
        version: text(&data["version"]["string"]),
        push_websocket: text(&data["capabilities"]["notify_push"]["endpoints"]["websocket"]),
        sse: data["capabilities"]["core"]["support_sse"].as_bool().unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_push_endpoint() {
        let body = br#"{"ocs":{"data":{"version":{"string":"31.0.0"},"capabilities":{"notify_push":{"type":["files"],"endpoints":{"websocket":"wss://h/push/ws"}}}}}}"#;
        let c = parse_capabilities(body).unwrap();
        assert_eq!(c.version.as_deref(), Some("31.0.0"));
        assert_eq!(c.push_websocket.as_deref(), Some("wss://h/push/ws"));
        assert!(!c.sse);
        assert_eq!(parse_capabilities(br#"{"ocs":{"data":{}}}"#).unwrap(), Capabilities::default());
        let oc = br#"{"ocs":{"data":{"version":{"string":"9.3.0"},"capabilities":{"core":{"support_sse":true,"status":{"product":"OpenCloud"}}}}}}"#;
        assert!(parse_capabilities(oc).unwrap().sse);
    }
}
