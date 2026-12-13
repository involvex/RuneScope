//! Rows the shell renders. Pure data: no network.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Github,
    Npm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceFilter {
    #[default]
    All,
    Github,
    Npm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortMode {
    #[default]
    Updated,
    Stars,
    Name,
}

/// How far back GitHub Discover may look via `pushed:>=`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityWindow {
    Days7,
    #[default]
    Days14,
    Days30,
    Days90,
    Any,
}

impl ActivityWindow {
    pub fn days(self) -> Option<u64> {
        match self {
            Self::Days7 => Some(7),
            Self::Days14 => Some(14),
            Self::Days30 => Some(30),
            Self::Days90 => Some(90),
            Self::Any => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Days7 => "7d",
            Self::Days14 => "14d",
            Self::Days30 => "30d",
            Self::Days90 => "90d",
            Self::Any => "Any",
        }
    }

}

/// GitHub Discover refetch for activity chips is needed only when search hits GitHub.
pub fn activity_triggers_fetch(source: SourceFilter) -> bool {
    matches!(source, SourceFilter::All | SourceFilter::Github)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub meta: String,
    pub body: String,
    pub url: String,
    #[serde(default)]
    pub stars: u64,
    #[serde(default)]
    pub date: String,
}

pub struct Preset {
    pub label: &'static str,
    pub github: &'static str,
    pub npm: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset { label: "Rust", github: "language:rust", npm: "keywords:rust" },
    Preset { label: "CLI", github: "topic:cli", npm: "keywords:cli" },
    Preset { label: "Tauri", github: "topic:tauri", npm: "keywords:tauri" },
    Preset { label: "TypeScript", github: "language:typescript", npm: "keywords:typescript" },
    Preset { label: "Bun", github: "topic:bun", npm: "keywords:bun" },
    Preset { label: "Zig", github: "language:zig", npm: "keywords:zig" },
    Preset { label: "Go", github: "language:go", npm: "keywords:golang" },
    Preset { label: "Wasm", github: "topic:webassembly", npm: "keywords:wasm" },
];

pub fn github_key(full_name: &str) -> String {
    format!("gh:{full_name}")
}

pub fn npm_key(name: &str) -> String {
    format!("npm:{name}")
}

pub fn github_parts(key: &str) -> Option<(&str, &str)> {
    let full = key.strip_prefix("gh:")?;
    let (owner, repo) = full.split_once('/')?;
    if owner.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    Some((owner, repo))
}

pub fn npm_name(key: &str) -> Option<&str> {
    let name = key.strip_prefix("npm:")?;
    if name.is_empty() { None } else { Some(name) }
}

/// Insert or remove `row` by key. Returns whether it is now watched.
pub fn toggle_watch(watch: &mut Vec<Row>, row: Row) -> bool {
    if let Some(i) = watch.iter().position(|w| w.key == row.key) {
        watch.remove(i);
        false
    } else {
        watch.push(row);
        true
    }
}

/// Keep discover-era stars / dates when a release or packument fetch omits them.
pub fn merge_kept(previous: &Row, mut updated: Row) -> Row {
    if updated.stars == 0 {
        updated.stars = previous.stars;
    }
    if updated.date.is_empty() {
        updated.date = previous.date.clone();
    }
    updated
}

pub fn preview(text: &str, lines: usize, max: usize) -> String {
    let mut out = String::new();
    for (i, line) in text.lines().take(lines).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
        if out.len() >= max {
            break;
        }
    }
    if out.len() > max {
        out.truncate(max);
        out.push('…');
    }
    out
}

/// `YYYY-MM-DD` for `unix_secs`, UTC.
pub fn ymd(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn days_ago(days: u64) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ymd(secs.saturating_sub(days * 86_400))
}

pub fn form_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn encode_npm_name(name: &str) -> String {
    name.replace('@', "%40").replace('/', "%2f")
}

pub fn matches_source(row: &Row, filter: SourceFilter) -> bool {
    match filter {
        SourceFilter::All => true,
        SourceFilter::Github => row.kind == Kind::Github,
        SourceFilter::Npm => row.kind == Kind::Npm,
    }
}

pub fn sort_rows(rows: &mut [Row], mode: SortMode) {
    match mode {
        SortMode::Name => rows.sort_by(|a, b| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase())),
        SortMode::Stars => rows.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| b.date.cmp(&a.date))),
        SortMode::Updated => rows.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.stars.cmp(&a.stars))),
    }
}

pub fn filter_sort(rows: &[Row], filter: SourceFilter, mode: SortMode) -> Vec<Row> {
    let mut out: Vec<Row> = rows.iter().filter(|r| matches_source(r, filter)).cloned().collect();
    sort_rows(&mut out, mode);
    out
}

pub fn github_sort_param(mode: SortMode) -> &'static str {
    match mode {
        SortMode::Stars => "stars",
        SortMode::Updated | SortMode::Name => "updated",
    }
}

/// Append `pushed:>=YYYY-MM-DD` when the window is not `Any`.
pub fn apply_activity_window(q: &mut String, window: ActivityWindow, since: impl FnOnce(u64) -> String) {
    if let Some(days) = window.days() {
        q.push_str(" pushed:>=");
        q.push_str(&since(days));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_1970() {
        assert_eq!(ymd(0), "1970-01-01");
        assert_eq!(ymd(86_400), "1970-01-02");
    }

    #[test]
    fn toggle_watch_adds_then_removes() {
        let row = Row {
            kind: Kind::Github,
            key: github_key("anoma/rune"),
            title: "anoma/rune".into(),
            meta: String::new(),
            body: String::new(),
            url: "https://github.com/anoma/rune".into(),
            stars: 0,
            date: String::new(),
        };
        let mut watch = Vec::new();
        assert!(toggle_watch(&mut watch, row.clone()));
        assert_eq!(watch.len(), 1);
        assert!(!toggle_watch(&mut watch, row));
        assert!(watch.is_empty());
    }

    #[test]
    fn keys_round_trip() {
        assert_eq!(github_parts("gh:anoma/rune"), Some(("anoma", "rune")));
        assert_eq!(npm_name("npm:@scope/pkg"), Some("@scope/pkg"));
        assert_eq!(encode_npm_name("@scope/pkg"), "%40scope%2fpkg");
    }

    #[test]
    fn preview_caps_lines() {
        let text = "a\nb\nc\nd";
        assert_eq!(preview(text, 2, 80), "a\nb");
    }

    #[test]
    fn filter_and_name_sort() {
        let rows = vec![
            Row {
                kind: Kind::Github,
                key: "gh:b/x".into(),
                title: "b/x".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 1,
                date: "2026-01-01".into(),
            },
            Row {
                kind: Kind::Npm,
                key: "npm:a".into(),
                title: "a".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 9,
                date: "2026-02-01".into(),
            },
        ];
        let only_npm = filter_sort(&rows, SourceFilter::Npm, SortMode::Name);
        assert_eq!(only_npm.len(), 1);
        assert_eq!(only_npm[0].key, "npm:a");
        let by_name = filter_sort(&rows, SourceFilter::All, SortMode::Name);
        assert_eq!(by_name[0].title, "a");
        assert_eq!(by_name[1].title, "b/x");
        let by_stars = filter_sort(&rows, SourceFilter::All, SortMode::Stars);
        assert_eq!(by_stars[0].title, "a");
        assert_eq!(by_stars[0].stars, 9);
    }

    #[test]
    fn activity_window_days_and_any() {
        assert_eq!(ActivityWindow::Days14.days(), Some(14));
        assert_eq!(ActivityWindow::Any.days(), None);
        assert!(activity_triggers_fetch(SourceFilter::All));
        assert!(!activity_triggers_fetch(SourceFilter::Npm));
    }

    #[test]
    fn apply_activity_window_optional() {
        let mut q = "language:rust".to_string();
        apply_activity_window(&mut q, ActivityWindow::Any, |_| "2026-01-01".into());
        assert_eq!(q, "language:rust");
        apply_activity_window(&mut q, ActivityWindow::Days14, |_| "2026-01-01".into());
        assert_eq!(q, "language:rust pushed:>=2026-01-01");
    }

    #[test]
    fn merge_kept_preserves_stars_and_empty_date() {
        let previous = Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: "Rust · 42 stars · 2026-01-01".into(),
            body: "desc".into(),
            url: "https://github.com/a/b".into(),
            stars: 42,
            date: "2026-01-01".into(),
        };
        let updated = Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: "2026-03-01 · v1.0".into(),
            body: "release notes".into(),
            url: "https://github.com/a/b/releases/tag/v1.0".into(),
            stars: 0,
            date: String::new(),
        };
        let merged = merge_kept(&previous, updated);
        assert_eq!(merged.stars, 42);
        assert_eq!(merged.date, "2026-01-01");
        assert_eq!(merged.meta, "2026-03-01 · v1.0");
        assert_eq!(merged.body, "release notes");
    }
}
