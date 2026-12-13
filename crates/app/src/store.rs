//! Watchlist JSON and the GitHub token. The token stays out of the watchlist file.

use std::path::{Path, PathBuf};

use rune::credentials::{CredentialError, Credentials};

use crate::model::{ActivityWindow, Row, SortMode, SourceFilter};

const SERVICE: &str = "dev.runescope.app";
const ACCOUNT: &str = "github";

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub source: SourceFilter,
    #[serde(default)]
    pub sort: SortMode,
    #[serde(default)]
    pub activity: ActivityWindow,
    #[serde(default)]
    pub preset: usize,
    /// Toolbar free-text query; empty means presets supply the GitHub/npm search strings.
    #[serde(default)]
    pub query: String,
}

pub fn data_dir() -> PathBuf {
    if let Some(dirs) = rune::dirs::AppDirs::new(SERVICE) {
        return dirs.data().to_path_buf();
    }
    PathBuf::from("runescope-data")
}

pub fn load_watch(dir: &Path) -> Vec<Row> {
    let path = dir.join("watchlist.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_watch(dir: &Path, rows: &[Row]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(rows).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("watchlist.json"), text).map_err(|e| e.to_string())
}

pub fn load_prefs(dir: &Path) -> Prefs {
    let path = dir.join("prefs.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Prefs::default() };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_prefs(dir: &Path, prefs: &Prefs) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("prefs.json"), text).map_err(|e| e.to_string())
}

pub fn cache_path(dir: &Path) -> PathBuf {
    dir.join("cache.json")
}

/// Desktop uses the platform credential store. Android has none, so the token sits in a private file.
pub fn read_token(dir: &Path) -> String {
    if let Ok(Some(cred)) = Credentials::system().read(SERVICE) {
        if let Ok(text) = std::str::from_utf8(cred.secret()) {
            let text = text.trim().to_string();
            if !text.is_empty() {
                return text;
            }
        }
    }
    std::fs::read_to_string(dir.join("github.token")).unwrap_or_default().trim().to_string()
}

pub fn write_token(dir: &Path, token: &str) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("empty token".into());
    }
    match Credentials::system().write(SERVICE, ACCOUNT, token.as_bytes()) {
        Ok(()) => {
            let _ = std::fs::remove_file(dir.join("github.token"));
            Ok(())
        }
        Err(CredentialError::Unsupported) => {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("github.token"), token).map_err(|e| e.to_string())
        }
        Err(err) => Err(err.to_string()),
    }
}

/// Remove a saved GitHub token from the credential store and any Android fallback file.
pub fn clear_token(dir: &Path) -> Result<(), String> {
    match Credentials::system().delete(SERVICE) {
        // `Ok(true)` deleted an entry; `Ok(false)` means nothing was stored (idempotent).
        Ok(_) => {
            let _ = std::fs::remove_file(dir.join("github.token"));
            Ok(())
        }
        Err(CredentialError::Unsupported) => {
            let _ = std::fs::remove_file(dir.join("github.token"));
            Ok(())
        }
        Err(err) => Err(err.to_string()),
    }
}

pub fn token_present(dir: &Path) -> bool {
    !read_token(dir).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ActivityWindow, Kind, Row, SortMode, SourceFilter};

    #[test]
    fn watchlist_round_trip() {
        let dir = std::env::temp_dir().join(format!("runescope-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let row = Row {
            kind: Kind::Npm,
            key: "npm:left-pad".into(),
            title: "left-pad".into(),
            meta: "latest 1.0.0".into(),
            body: String::new(),
            url: "https://www.npmjs.com/package/left-pad".into(),
            stars: 0,
            date: String::new(),
        };
        save_watch(&dir, &[row.clone()]).unwrap();
        let loaded = load_watch(&dir);
        assert_eq!(loaded, vec![row]);
        let prefs = Prefs {
            source: SourceFilter::Github,
            sort: SortMode::Stars,
            activity: ActivityWindow::Days30,
            preset: 2,
            query: "rune ui".into(),
        };
        save_prefs(&dir, &prefs).unwrap();
        assert_eq!(load_prefs(&dir), prefs);
        // Older prefs.json without `query` still loads.
        std::fs::write(
            dir.join("prefs.json"),
            r#"{"source":"All","sort":"Updated","activity":"Days14","preset":0}"#,
        )
        .unwrap();
        assert_eq!(load_prefs(&dir).query, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_token_removes_fallback_file() {
        let dir = std::env::temp_dir().join(format!("runescope-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("github.token"), "ghp_test").unwrap();
        clear_token(&dir).unwrap();
        assert!(!dir.join("github.token").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_token_rejects_empty() {
        let dir = std::env::temp_dir().join(format!("runescope-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(write_token(&dir, "   ").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
