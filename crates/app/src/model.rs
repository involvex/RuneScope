//! Rows the shell renders. Pure data: no network.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Github,
    Npm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub meta: String,
    pub body: String,
    pub url: String,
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
}
