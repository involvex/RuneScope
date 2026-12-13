//! Blocking GET with an ETag cache. Runs on a `Latest` worker, never on the UI thread.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 80;

#[derive(Clone, Debug)]
pub struct Fetched {
    #[allow(dead_code)] // asserted in unit tests; production reads body + remaining
    pub status: u16,
    pub body: String,
    #[allow(dead_code)] // asserted in unit tests
    pub from_cache: bool,
    /// GitHub `x-ratelimit-remaining` when the response included it.
    pub remaining: Option<u32>,
}

/// Status-bar fragment when GitHub reported remaining request budget.
pub fn github_quota_note(remaining: Option<u32>) -> Option<String> {
    remaining.map(|n| format!("{n} GitHub left"))
}

/// Append ` · N GitHub left` when `remaining` is present.
pub fn with_github_quota(base: String, remaining: Option<u32>) -> String {
    match github_quota_note(remaining) {
        Some(note) if base.is_empty() => note,
        Some(note) => format!("{base} · {note}"),
        None => base,
    }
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
        // ureq 2.x surfaces 304 (and other non-2xx) as Error::Status, not Ok.
        Err(ureq::Error::Status(status, resp)) => {
            let remaining = remaining_of(&resp);
            if status == 304 {
                return not_modified(cache, url, remaining);
            }
            let body = read_limited(resp).unwrap_or_default();
            classify_error(status, remaining, &body)
        }
        Err(err) => Err(GetError::Transport(err.to_string())),
    }
}

fn finish(cache: &mut Cache, url: &str, resp: ureq::Response) -> Result<Fetched, GetError> {
    let status = resp.status();
    let remaining = remaining_of(&resp);
    let etag = resp.header("etag").map(str::to_string);
    if status == 304 {
        return not_modified(cache, url, remaining);
    }
    let body = read_limited(resp)?;
    cache.remember(url, etag, body.clone());
    Ok(Fetched { status, body, from_cache: false, remaining })
}

/// Reuse the ETag-cached body. Does not rewrite the cache entry.
fn not_modified(cache: &Cache, url: &str, remaining: Option<u32>) -> Result<Fetched, GetError> {
    let Some(entry) = cache.entries.get(url) else {
        return Err(GetError::Status {
            status: 304,
            message: "not modified, nothing cached".into(),
        });
    };
    Ok(Fetched {
        status: 304,
        body: entry.body.clone(),
        from_cache: true,
        remaining,
    })
}

fn remaining_of(resp: &ureq::Response) -> Option<u32> {
    resp.header("x-ratelimit-remaining")?.parse().ok()
}

/// Real GitHub rate limits are 429, or 403 when remaining is 0 / the body says so.
/// A 404 with remaining 0 (tag-only repo at the end of the budget) is not a stop.
fn is_rate(status: u16, remaining: Option<u32>, body: &str) -> bool {
    if status == 429 {
        return true;
    }
    if status == 403 {
        return remaining == Some(0) || body.to_ascii_lowercase().contains("rate limit");
    }
    false
}

fn classify_error(status: u16, remaining: Option<u32>, body: &str) -> Result<Fetched, GetError> {
    let message = api_message(body);
    if is_rate(status, remaining, body) {
        Err(GetError::Rate { status, message })
    } else {
        Err(GetError::Status { status, message })
    }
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

    #[test]
    fn not_modified_returns_cached_body() {
        let mut cache = Cache::default();
        cache.remember("https://example.test/a", Some("\"etag\"".into()), "cached-body".into());
        let fetched = not_modified(&cache, "https://example.test/a", Some(5)).unwrap();
        assert_eq!(fetched.status, 304);
        assert!(fetched.from_cache);
        assert_eq!(fetched.body, "cached-body");
        assert_eq!(fetched.remaining, Some(5));
        assert_eq!(cache.entries["https://example.test/a"].body, "cached-body");
    }

    #[test]
    fn not_modified_without_cache_is_error() {
        let cache = Cache::default();
        match not_modified(&cache, "https://example.test/a", None) {
            Err(GetError::Status { status: 304, message }) => {
                assert!(message.contains("nothing cached"));
            }
            other => panic!("expected Status 304, got {other:?}"),
        }
    }

    #[test]
    fn rate_limit_is_429_or_rate_limit_403() {
        assert!(is_rate(429, None, ""));
        assert!(is_rate(403, Some(0), ""));
        assert!(is_rate(403, Some(10), "API rate limit exceeded"));
        assert!(!is_rate(404, Some(0), "Not Found"));
        assert!(!is_rate(403, Some(10), "Forbidden"));
        assert!(!is_rate(500, Some(0), ""));
    }

    #[test]
    fn classify_keeps_404_with_remaining_zero_as_status() {
        match classify_error(404, Some(0), r#"{"message":"Not Found"}"#) {
            Err(GetError::Status { status: 404, message }) => {
                assert_eq!(message, "Not Found");
            }
            other => panic!("expected Status 404, got {other:?}"),
        }
    }

    #[test]
    fn classify_marks_403_remaining_zero_and_429_as_rate() {
        match classify_error(403, Some(0), r#"{"message":"API rate limit exceeded"}"#) {
            Err(GetError::Rate { status: 403, .. }) => {}
            other => panic!("expected Rate 403, got {other:?}"),
        }
        match classify_error(429, None, r#"{"message":"Too Many Requests"}"#) {
            Err(GetError::Rate { status: 429, .. }) => {}
            other => panic!("expected Rate 429, got {other:?}"),
        }
    }

    #[test]
    fn github_quota_note_formats_remaining() {
        assert_eq!(github_quota_note(None), None);
        assert_eq!(github_quota_note(Some(0)).as_deref(), Some("0 GitHub left"));
        assert_eq!(github_quota_note(Some(29)).as_deref(), Some("29 GitHub left"));
        assert_eq!(with_github_quota("20 repos".into(), Some(28)), "20 repos · 28 GitHub left");
        assert_eq!(with_github_quota("Refreshed 3".into(), None), "Refreshed 3");
        assert_eq!(with_github_quota(String::new(), Some(1)), "1 GitHub left");
    }
}
