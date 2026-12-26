//! Test harness for runs against a real Nextcloud: a counting, fault-injecting HTTP proxy and a
//! disposable remote folder per test.

use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bedrock_dav::Client;
use bedrock_dav::webdav::{Folder, Precondition, nextcloud_files_path};
use bedrock_sync::{Config, Engine};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// A fresh mtime (seconds) for writes by "other devices". Nextcloud keeps a file's ETag when an overwrite
/// has the same size and mtime, or comes within the same second without `X-OC-MTime`; real clients send
/// distinct mtimes, and so do these simulated ones.
pub fn other_device_mtime() -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let _ = NEXT.compare_exchange(0, base + 100_000, Ordering::SeqCst, Ordering::SeqCst);
    NEXT.fetch_add(1, Ordering::SeqCst)
}

pub struct Env {
    pub url: String,
    pub user: String,
    pub pass: String,
}

/// Credentials come only from the environment; tests skip without them.
pub fn env() -> Option<Env> {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    Some(Env { url: get("BEDROCK_NC_URL")?, user: get("BEDROCK_NC_USER")?, pass: get("BEDROCK_NC_PASS")? })
}

#[derive(Clone)]
pub enum Fault {
    /// Answer with this status instead of forwarding.
    Status(u16),
    /// Close the connection without answering.
    Drop,
    /// Another device writes this body to the same URL first, then the request is forwarded.
    RaceWrite(Vec<u8>),
}

struct Rule {
    method: String,
    path_contains: String,
    fault: Fault,
    remaining: usize,
}

#[derive(Default)]
pub struct Shared {
    pub requests: AtomicUsize,
    rules: Mutex<Vec<Rule>>,
}

impl Shared {
    pub fn count(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    pub fn reset(&self) {
        self.requests.store(0, Ordering::SeqCst);
    }

    pub fn inject(&self, method: &str, path_contains: &str, fault: Fault, times: usize) {
        let rule = Rule { method: method.into(), path_contains: path_contains.into(), fault, remaining: times };
        self.rules.lock().unwrap().push(rule);
    }

    fn take(&self, method: &str, path: &str) -> Option<Fault> {
        let mut rules = self.rules.lock().unwrap();
        let rule =
            rules.iter_mut().find(|r| r.remaining > 0 && r.method == method && path.contains(&r.path_contains))?;
        rule.remaining -= 1;
        Some(rule.fault.clone())
    }
}

/// Plain-HTTP proxy on localhost forwarding to the real server.
pub async fn start_proxy(upstream: &url::Url) -> (String, Arc<Shared>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let shared = Arc::new(Shared::default());
    let origin = upstream.origin().ascii_serialization();
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let s = shared.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { return };
            tokio::spawn(serve(sock, origin.clone(), http.clone(), s.clone()));
        }
    });
    (format!("http://{addr}{}", upstream.path()), shared)
}

async fn serve(sock: TcpStream, origin: String, http: reqwest::Client, shared: Arc<Shared>) {
    let mut rd = BufReader::new(sock);
    loop {
        let mut line = String::new();
        if rd.read_line(&mut line).await.unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (Some(method), Some(path)) = (parts.next().map(str::to_owned), parts.next().map(str::to_owned)) else {
            return;
        };
        let mut headers = Vec::new();
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            rd.read_line(&mut h).await.unwrap();
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                let (k, v) = (k.trim().to_owned(), v.trim().to_owned());
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.parse().unwrap();
                }
                headers.push((k, v));
            }
        }
        let mut body = vec![0; len];
        rd.read_exact(&mut body).await.unwrap();
        shared.requests.fetch_add(1, Ordering::SeqCst);

        let url = format!("{origin}{path}");
        let forward = |m: &str, body: Vec<u8>| {
            let mut req = http.request(reqwest::Method::from_bytes(m.as_bytes()).unwrap(), &url);
            for (k, v) in &headers {
                let skip = ["host", "connection", "content-length"].iter().any(|s| k.eq_ignore_ascii_case(s));
                if !skip {
                    // Destination headers name the proxy; the server must see its own origin.
                    let v =
                        if k.eq_ignore_ascii_case("destination") { rewrite_destination(v, &origin) } else { v.clone() };
                    req = req.header(k, v);
                }
            }
            req.body(body)
        };
        let (status, resp_headers, resp_body) = match shared.take(&method, &path) {
            Some(Fault::Drop) => return,
            Some(Fault::Status(code)) => (code, Vec::new(), Vec::new()),
            other => {
                if let Some(Fault::RaceWrite(content)) = other {
                    // Unconditional write by "another device"; the original request's If-Match then fails.
                    let mtime = other_device_mtime().to_string();
                    let mut req = http.request(reqwest::Method::PUT, &url).header("X-OC-MTime", mtime);
                    for (k, v) in &headers {
                        if k.eq_ignore_ascii_case("authorization") {
                            req = req.header(k, v);
                        }
                    }
                    req.body(content).send().await.unwrap().error_for_status().unwrap();
                }
                match forward(&method, body).send().await {
                    Ok(res) => {
                        let status = res.status().as_u16();
                        let hs: Vec<(String, String)> = res
                            .headers()
                            .iter()
                            .filter(|(k, _)| {
                                !["transfer-encoding", "connection", "content-length"].contains(&k.as_str())
                            })
                            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_owned()))
                            .collect();
                        (status, hs, res.bytes().await.map(|b| b.to_vec()).unwrap_or_default())
                    }
                    Err(_) => return,
                }
            }
        };
        let mut out = format!("HTTP/1.1 {status} X\r\n");
        for (k, v) in resp_headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str(&format!("content-length: {}\r\nconnection: keep-alive\r\n\r\n", resp_body.len()));
        let sock = rd.get_mut();
        if sock.write_all(out.as_bytes()).await.is_err() || sock.write_all(&resp_body).await.is_err() {
            return;
        }
    }
}

fn rewrite_destination(v: &str, origin: &str) -> String {
    let u = url::Url::parse(v).unwrap();
    format!("{origin}{}", u.path())
}

/// A uniquely named remote folder, deleted when dropped.
pub struct Remote {
    pub env: Env,
    pub name: String,
    /// Direct access, for edits by "another device"; not counted by the proxy.
    pub direct: Folder,
    pub proxy_base: String,
    pub proxy: Arc<Shared>,
}

impl Remote {
    pub async fn new() -> Option<Self> {
        let env = env()?;
        let name = format!("bedrock-test-{}", uuid::Uuid::new_v4().simple());
        let client = Client::new(&env.url, &env.user, &env.pass).unwrap();
        let direct = Folder::new(client, &nextcloud_files_path(&env.user, &name)).unwrap();
        direct.client().request("MKCOL", direct.root().as_str(), &[], None).await.unwrap();
        let (proxy_base, proxy) = start_proxy(&url::Url::parse(&env.url).unwrap()).await;
        Some(Self { env, name, direct, proxy_base, proxy })
    }

    pub fn engine(&self, dir: &Path, device: &str) -> Engine {
        self.engine_with(dir, device, true, Some(nextcloud_files_path(&self.env.user, &self.name)))
    }

    /// `remote_root: None` addresses the folder by its full URL, as a generic WebDAV server would be.
    pub fn engine_with(&self, dir: &Path, device: &str, nextcloud: bool, remote_root: Option<String>) -> Engine {
        let client = Client::new(&self.proxy_base, &self.env.user, &self.env.pass).unwrap();
        let remote_root = remote_root
            .unwrap_or_else(|| client.url(&nextcloud_files_path(&self.env.user, &self.name)).unwrap().to_string());
        let local = dir.join("local");
        std::fs::create_dir_all(&local).unwrap();
        Engine::new(Config {
            local_root: local,
            db_path: dir.join("index.db"),
            client,
            account: format!("{}|{}", self.proxy_base, self.env.user),
            remote_root,
            device: device.into(),
            ignore: vec![],
            max_file_size: None,
            nextcloud,
        })
        .unwrap()
    }

    pub async fn put(&self, rel: &str, text: &str) {
        self.direct.put(rel, text.as_bytes().to_vec(), Precondition::None, Some(other_device_mtime())).await.unwrap();
    }

    pub async fn get(&self, rel: &str) -> Option<String> {
        match self.direct.get(rel).await {
            Ok(d) => Some(String::from_utf8(d.body).unwrap()),
            Err(e) if e.status() == Some(404) => None,
            Err(e) => panic!("{e}"),
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        let (url, user, pass, name) =
            (self.env.url.clone(), self.env.user.clone(), self.env.pass.clone(), self.name.clone());
        // Drop cannot await, and the test's runtime is blocked here, so a fresh client on a short-lived
        // runtime of its own deletes the folder.
        let _ = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let folder =
                Folder::new(Client::new(&url, &user, &pass).unwrap(), &nextcloud_files_path(&user, &name)).unwrap();
            rt.block_on(folder.delete("", None))
        })
        .join();
    }
}
