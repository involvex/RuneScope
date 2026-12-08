//! Blocking GET with an ETag cache. Runs on a `Latest` worker, never on the UI thread.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 80;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Fetched {
    pub status: u16,
    pub body: String,
    pub from_cache: bool,
    pub remaining: Option<u32>,
}

#[derive(Debug)]
pub enum GetError {
    Rate { status: u16, message: String },
    Status { status: u16, message: String },
    Transport(String),
    TooLarge,
}

impl std::fmt::Display for GetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rate { status, message } => write!(f, "rate limit ({status}): {message}"),
            Self::Status { status, message } => write!(f, "HTTP {status}: {message}"),
            Self::Transport(msg) => write!(f, "{msg}"),
            Self::TooLarge => write!(f, "response exceeded 4 MB"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    etag: String,
    body: String,
    fetched_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cache {
    entries: BTreeMap<String, Entry>,
}

impl Cache {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    fn remember(&mut self, url: &str, etag: Option<String>, body: String) {
        let Some(etag) = etag.filter(|e| !e.is_empty()) else { return };
        self.entries.insert(url.to_string(), Entry { etag, body, fetched_at: now_secs() });
        while self.entries.len() > MAX_ENTRIES {
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.fetched_at).map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(25))
        .build()
}

pub fn get(
    agent: &ureq::Agent,
    cache: &mut Cache,
    url: &str,
    headers: &[(String, String)],
) -> Result<Fetched, GetError> {
    let mut req = agent.get(url);
    for (name, value) in headers {
        req = req.set(name, value);
    }
    if let Some(entry) = cache.entries.get(url) {
        req = req.set("If-None-Match", &entry.etag);
    }
    match req.call() {
        Ok(resp) => finish(cache, url, resp),
        Err(ureq::Error::Status(status, resp)) => {
            let remaining = remaining_of(&resp);
            let body = read_limited(resp).unwrap_or_default();
            let message = api_message(&body);
            if is_rate(status, remaining, &body) {
                Err(GetError::Rate { status, message })
            } else {
                Err(GetError::Status { status, message })
            }
        }
        Err(err) => Err(GetError::Transport(err.to_string())),
    }
}

fn finish(cache: &mut Cache, url: &str, resp: ureq::Response) -> Result<Fetched, GetError> {
    let status = resp.status();
    let remaining = remaining_of(&resp);
    let etag = resp.header("etag").map(str::to_string);
    if status == 304 {
        let Some(entry) = cache.entries.get(url) else {
            return Err(GetError::Status { status: 304, message: "not modified, nothing cached".into() });
        };
        return Ok(Fetched { status, body: entry.body.clone(), from_cache: true, remaining });
    }
    let body = read_limited(resp)?;
    cache.remember(url, etag, body.clone());
    Ok(Fetched { status, body, from_cache: false, remaining })
}

fn remaining_of(resp: &ureq::Response) -> Option<u32> {
    resp.header("x-ratelimit-remaining")?.parse().ok()
}

fn is_rate(status: u16, remaining: Option<u32>, body: &str) -> bool {
    status == 429 || remaining == Some(0) || body.to_ascii_lowercase().contains("rate limit")
}

fn read_limited(resp: ureq::Response) -> Result<String, GetError> {
    let mut buf = Vec::new();
    resp.into_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| GetError::Transport(e.to_string()))?;
    if buf.len() > MAX_BODY {
        return Err(GetError::TooLarge);
    }
    String::from_utf8(buf).map_err(|e| GetError::Transport(e.to_string()))
}

fn api_message(body: &str) -> String {
    #[derive(Deserialize)]
    struct Msg { message: Option<String> }
    serde_json::from_str::<Msg>(body)
        .ok()
        .and_then(|m| m.message)
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| crate::model::preview(body, 2, 180))
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trip_keeps_etag_body() {
        let dir = std::env::temp_dir().join(format!("runescope-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cache.json");
        let mut cache = Cache::default();
        cache.remember("https://example.test/a", Some("\"abc\"".into()), "body".into());
        cache.save(&path).unwrap();
        let loaded = Cache::load(&path);
        assert_eq!(loaded.entries["https://example.test/a"].body, "body");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
