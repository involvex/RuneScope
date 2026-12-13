//! Blocking GET with an ETag cache. Runs on a `Latest` worker, never on the UI thread.
//! Parallel Discover / Watch / Detail jobs share one in-memory map per cache path (mutex).

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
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

/// Show remaining budget in the status bar only when it is this low or lower.
const QUOTA_STATUS_MAX: u32 = 20;

/// Status-bar fragment when GitHub reported a tight remaining request budget.
pub fn github_quota_note(remaining: Option<u32>) -> Option<String> {
    remaining
        .filter(|&n| n <= QUOTA_STATUS_MAX)
        .map(|n| format!("{n} GitHub left"))
}

/// Append ` · N GitHub left` when remaining is present and at or below [`QUOTA_STATUS_MAX`].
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
struct CacheData {
    entries: BTreeMap<String, Entry>,
}

impl CacheData {
    fn load_file(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn remember(&mut self, url: &str, etag: Option<String>, body: String) {
        let Some(etag) = etag.filter(|e| !e.is_empty()) else {
            return;
        };
        self.entries.insert(
            url.to_string(),
            Entry {
                etag,
                body,
                fetched_at: now_secs(),
            },
        );
        while self.entries.len() > MAX_ENTRIES {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.fetched_at)
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }
}

fn registry() -> &'static Mutex<HashMap<PathBuf, Arc<Mutex<CacheData>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<CacheData>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Shared ETag body cache. `load(path)` returns handles that share one mutex-guarded map per path
/// so parallel job slots cannot clobber each other's entries on save.
#[derive(Clone, Debug)]
pub struct Cache {
    data: Arc<Mutex<CacheData>>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            data: Arc::new(Mutex::new(CacheData::default())),
        }
    }
}

impl Cache {
    /// Load (or join) the process-wide cache for `path`.
    pub fn load(path: &Path) -> Self {
        let key = path.to_path_buf();
        let mut map = registry().lock().expect("cache registry");
        let data = map
            .entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(CacheData::load_file(path))))
            .clone();
        Self { data }
    }

    /// Persist under the cache mutex so a concurrent `remember` cannot be lost to a stale write.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let guard = self.data.lock().expect("cache");
        let text = serde_json::to_string(&*guard).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    fn etag(&self, url: &str) -> Option<String> {
        self.data
            .lock()
            .expect("cache")
            .entries
            .get(url)
            .map(|e| e.etag.clone())
    }

    fn remember(&self, url: &str, etag: Option<String>, body: String) {
        self.data.lock().expect("cache").remember(url, etag, body);
    }

    fn cached_body(&self, url: &str) -> Option<String> {
        self.data
            .lock()
            .expect("cache")
            .entries
            .get(url)
            .map(|e| e.body.clone())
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
    if let Some(etag) = cache.etag(url) {
        req = req.set("If-None-Match", &etag);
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

fn finish(cache: &Cache, url: &str, resp: ureq::Response) -> Result<Fetched, GetError> {
    let status = resp.status();
    let remaining = remaining_of(&resp);
    let etag = resp.header("etag").map(str::to_string);
    if status == 304 {
        return not_modified(cache, url, remaining);
    }
    let body = read_limited(resp)?;
    cache.remember(url, etag, body.clone());
    Ok(Fetched {
        status,
        body,
        from_cache: false,
        remaining,
    })
}

/// Reuse the ETag-cached body. Does not rewrite the cache entry.
fn not_modified(cache: &Cache, url: &str, remaining: Option<u32>) -> Result<Fetched, GetError> {
    let Some(body) = cache.cached_body(url) else {
        return Err(GetError::Status {
            status: 304,
            message: "not modified, nothing cached".into(),
        });
    };
    Ok(Fetched {
        status: 304,
        body,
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
    struct Msg {
        message: Option<String>,
    }
    serde_json::from_str::<Msg>(body)
        .ok()
        .and_then(|m| m.message)
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| crate::model::preview(body, 2, 180))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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
        // Private (non-registry) cache for a clean round-trip of the on-disk format.
        let cache = Cache::default();
        cache.remember("https://example.test/a", Some("\"abc\"".into()), "body".into());
        cache.save(&path).unwrap();
        // Bypass registry: read file into a fresh private cache and compare.
        let loaded = CacheData::load_file(&path);
        assert_eq!(loaded.entries["https://example.test/a"].body, "body");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shared_load_merges_parallel_worker_entries() {
        let dir = std::env::temp_dir().join(format!(
            "runescope-cache-shared-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cache.json");

        let a = Cache::load(&path);
        let b = Cache::load(&path);
        a.remember("https://example.test/a", Some("\"a\"".into()), "body-a".into());
        b.remember("https://example.test/b", Some("\"b\"".into()), "body-b".into());
        // Stale private snapshot would drop B; shared map keeps both.
        a.save(&path).unwrap();

        let on_disk = CacheData::load_file(&path);
        assert_eq!(on_disk.entries["https://example.test/a"].body, "body-a");
        assert_eq!(on_disk.entries["https://example.test/b"].body, "body-b");
        assert_eq!(b.cached_body("https://example.test/a").as_deref(), Some("body-a"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn not_modified_returns_cached_body() {
        let cache = Cache::default();
        cache.remember(
            "https://example.test/a",
            Some("\"etag\"".into()),
            "cached-body".into(),
        );
        let fetched = not_modified(&cache, "https://example.test/a", Some(5)).unwrap();
        assert_eq!(fetched.status, 304);
        assert!(fetched.from_cache);
        assert_eq!(fetched.body, "cached-body");
        assert_eq!(fetched.remaining, Some(5));
        assert_eq!(
            cache.cached_body("https://example.test/a").as_deref(),
            Some("cached-body")
        );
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
        assert_eq!(github_quota_note(Some(20)).as_deref(), Some("20 GitHub left"));
        assert_eq!(github_quota_note(Some(9)).as_deref(), Some("9 GitHub left"));
        assert_eq!(github_quota_note(Some(21)), None);
        assert_eq!(github_quota_note(Some(29)), None);
        assert_eq!(with_github_quota("20 repos".into(), Some(28)), "20 repos");
        assert_eq!(
            with_github_quota("20 repos".into(), Some(9)),
            "20 repos · 9 GitHub left"
        );
        assert_eq!(with_github_quota("Refreshed 3".into(), None), "Refreshed 3");
        assert_eq!(with_github_quota(String::new(), Some(1)), "1 GitHub left");
    }
}
