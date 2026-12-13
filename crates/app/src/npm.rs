//! npm Registry: relevance search, weekly downloads, dist-tags / publish times.

use crate::http::{Cache, GetError, agent, get};
use crate::model::{Kind, Row, encode_npm_name, form_encode, npm_key, npm_name, preview};

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct SearchResp {
    objects: Vec<NpmObj>,
}

#[derive(Deserialize)]
struct NpmObj {
    package: NpmPkg,
}

#[derive(Deserialize)]
struct NpmPkg {
    name: String,
    version: String,
    description: Option<String>,
    date: Option<String>,
    links: Option<NpmLinks>,
}

#[derive(Deserialize)]
struct NpmLinks {
    npm: Option<String>,
}

#[derive(Deserialize)]
struct Packument {
    #[serde(rename = "dist-tags")]
    dist_tags: BTreeMap<String, String>,
    #[serde(default)]
    time: BTreeMap<String, String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct VersionDoc {
    version: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct DownloadsPoint {
    downloads: u64,
}

pub fn search(cache: &mut Cache, text: &str) -> Result<Vec<Row>, String> {
    let url = format!(
        "https://registry.npmjs.org/-/v1/search?text={}&size=15",
        form_encode(text)
    );
    let fetched = get(&agent(), cache, &url, &npm_headers()).map_err(|e| e.to_string())?;
    let mut rows = parse_search(&fetched.body).map_err(|e| format!("npm search: {e}"))?;
    enrich_downloads(cache, &mut rows);
    Ok(rows)
}

pub fn package(cache: &mut Cache, key: &str) -> Result<Row, String> {
    let name = npm_name(key).ok_or_else(|| "not an npm watch key".to_string())?;
    let url = format!("https://registry.npmjs.org/{}", encode_npm_name(name));
    let mut row = match get(&agent(), cache, &url, &npm_headers()) {
        Ok(fetched) => parse_packument(key, &fetched.body).map_err(|e| format!("packument: {e}"))?,
        Err(GetError::TooLarge) => latest_only(cache, key, name)?,
        Err(err) => return Err(err.to_string()),
    };
    if let Some(downloads) = fetch_downloads(cache, name) {
        apply_downloads(&mut row, downloads);
    }
    Ok(row)
}

fn latest_only(cache: &mut Cache, key: &str, name: &str) -> Result<Row, String> {
    let url = format!("https://registry.npmjs.org/{}/latest", encode_npm_name(name));
    let fetched = get(&agent(), cache, &url, &npm_headers()).map_err(|e| e.to_string())?;
    let doc: VersionDoc = serde_json::from_str(&fetched.body).map_err(|e| e.to_string())?;
    Ok(Row {
        kind: Kind::Npm,
        key: key.to_string(),
        title: name.to_string(),
        meta: format!("latest {} · packument too large for a date", doc.version.unwrap_or_default()),
        body: doc.description.unwrap_or_default(),
        url: format!("https://www.npmjs.com/package/{name}"),
        stars: 0,
        date: String::new(),
    })
}

pub fn parse_search(body: &str) -> Result<Vec<Row>, String> {
    let parsed: SearchResp = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(parsed.objects.into_iter().map(|o| pkg_row(o.package)).collect())
}

pub fn parse_packument(key: &str, body: &str) -> Result<Row, String> {
    let doc: Packument = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let name = npm_name(key).unwrap_or(key).to_string();
    let latest = doc.dist_tags.get("latest").cloned().unwrap_or_else(|| "—".into());
    let when = doc
        .time
        .get(&latest)
        .or_else(|| doc.time.get("modified"))
        .map(|t| t.chars().take(10).collect::<String>())
        .unwrap_or_default();
    let next = doc.dist_tags.get("next").map(|v| format!(" · next {v}")).unwrap_or_default();
    Ok(Row {
        kind: Kind::Npm,
        key: key.to_string(),
        title: name.clone(),
        meta: format!("latest {latest}{next} · {when}"),
        body: preview(&doc.description.unwrap_or_default(), 8, 320),
        url: format!("https://www.npmjs.com/package/{name}"),
        stars: 0,
        date: when,
    })
}

fn pkg_row(pkg: NpmPkg) -> Row {
    let when = pkg.date.unwrap_or_default().chars().take(10).collect::<String>();
    let url = pkg
        .links
        .and_then(|l| l.npm)
        .unwrap_or_else(|| format!("https://www.npmjs.com/package/{}", pkg.name));
    Row {
        kind: Kind::Npm,
        key: npm_key(&pkg.name),
        title: pkg.name,
        meta: format!("v{} · {when} · ranked by relevance", pkg.version),
        body: pkg.description.unwrap_or_default(),
        url,
        stars: 0,
        date: when,
    }
}

/// Attach last-week download totals. Failures leave rows unchanged.
fn enrich_downloads(cache: &mut Cache, rows: &mut [Row]) {
    let names: Vec<String> = rows.iter().filter_map(|r| npm_name(&r.key).map(str::to_string)).collect();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut unscoped = Vec::new();
    for name in &names {
        if name.starts_with('@') {
            if let Some(downloads) = fetch_downloads(cache, name) {
                counts.insert(name.clone(), downloads);
            }
        } else {
            unscoped.push(name.as_str());
        }
    }
    if !unscoped.is_empty() {
        // Bulk endpoint caps at 128; Discover returns ≤15 so one batch is enough.
        let joined = unscoped.join(",");
        let url = format!("https://api.npmjs.org/downloads/point/last-week/{joined}");
        if let Ok(fetched) = get(&agent(), cache, &url, &npm_headers()) {
            if let Ok(map) = parse_downloads_bulk(&fetched.body) {
                counts.extend(map);
            }
        }
    }
    for row in rows.iter_mut() {
        let Some(name) = npm_name(&row.key) else { continue };
        if let Some(&downloads) = counts.get(name) {
            apply_downloads(row, downloads);
        }
    }
}

fn fetch_downloads(cache: &mut Cache, name: &str) -> Option<u64> {
    let url = format!(
        "https://api.npmjs.org/downloads/point/last-week/{}",
        encode_npm_name(name)
    );
    let fetched = get(&agent(), cache, &url, &npm_headers()).ok()?;
    parse_downloads_point(&fetched.body).ok()
}

pub fn parse_downloads_point(body: &str) -> Result<u64, String> {
    let parsed: DownloadsPoint = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(parsed.downloads)
}

pub fn parse_downloads_bulk(body: &str) -> Result<BTreeMap<String, u64>, String> {
    let parsed: BTreeMap<String, Option<DownloadsPoint>> =
        serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(parsed
        .into_iter()
        .filter_map(|(name, point)| point.map(|p| (name, p.downloads)))
        .collect())
}

/// Put weekly downloads into `stars` so Stars sort works for npm rows.
pub fn apply_downloads(row: &mut Row, downloads: u64) {
    row.stars = downloads;
    let label = format_downloads(downloads);
    if row.meta.contains("dl/wk") {
        return;
    }
    if row.meta.contains("ranked by relevance") {
        row.meta = row.meta.replacen("ranked by relevance", &format!("{label} dl/wk"), 1);
    } else if !row.meta.is_empty() {
        row.meta.push_str(" · ");
        row.meta.push_str(&label);
        row.meta.push_str(" dl/wk");
    } else {
        row.meta = format!("{label} dl/wk");
    }
}

pub fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        let whole = n / 1_000_000;
        let frac = (n % 1_000_000) / 100_000;
        if frac == 0 {
            format!("{whole}M")
        } else {
            format!("{whole}.{frac}M")
        }
    } else if n >= 1_000 {
        let whole = n / 1_000;
        let frac = (n % 1_000) / 100;
        if frac == 0 {
            format!("{whole}k")
        } else {
            format!("{whole}.{frac}k")
        }
    } else {
        n.to_string()
    }
}

fn npm_headers() -> Vec<(String, String)> {
    vec![
        ("User-Agent".into(), "RuneScope".into()),
        ("Accept".into(), "application/json".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = r#"{
      "objects": [{
        "package": {
          "name": "@scope/pkg",
          "version": "2.0.0",
          "description": "a cli",
          "date": "2026-11-01T00:00:00.000Z",
          "links": { "npm": "https://www.npmjs.com/package/@scope/pkg" }
        }
      }]
    }"#;

    const PACK: &str = r#"{
      "dist-tags": { "latest": "2.0.0", "next": "3.0.0-rc.1" },
      "time": { "modified": "2026-12-01T00:00:00.000Z", "2.0.0": "2026-11-20T00:00:00.000Z" },
      "description": "notes",
      "versions": { "0.0.1": { "version": "0.0.1" } }
    }"#;

    const POINT: &str = r#"{
      "downloads": 12345,
      "start": "2026-12-01",
      "end": "2026-12-07",
      "package": "left-pad"
    }"#;

    const BULK: &str = r#"{
      "left-pad": { "downloads": 100, "start": "2026-12-01", "end": "2026-12-07", "package": "left-pad" },
      "express": { "downloads": 2500000, "start": "2026-12-01", "end": "2026-12-07", "package": "express" }
    }"#;

    #[test]
    fn parses_search_as_relevance() {
        let rows = parse_search(SEARCH).unwrap();
        assert_eq!(rows[0].key, "npm:@scope/pkg");
        assert!(rows[0].meta.contains("relevance"));
        assert!(rows[0].meta.contains("2026-11-01"));
    }

    #[test]
    fn packument_uses_latest_time_and_ignores_versions() {
        let row = parse_packument("npm:@scope/pkg", PACK).unwrap();
        assert!(row.meta.contains("latest 2.0.0"));
        assert!(row.meta.contains("next 3.0.0-rc.1"));
        assert!(row.meta.contains("2026-11-20"));
        assert_eq!(row.body, "notes");
    }

    #[test]
    fn parses_downloads_point_and_bulk() {
        assert_eq!(parse_downloads_point(POINT).unwrap(), 12_345);
        let map = parse_downloads_bulk(BULK).unwrap();
        assert_eq!(map.get("left-pad"), Some(&100));
        assert_eq!(map.get("express"), Some(&2_500_000));
    }

    #[test]
    fn format_downloads_compacts() {
        assert_eq!(format_downloads(42), "42");
        assert_eq!(format_downloads(1_200), "1.2k");
        assert_eq!(format_downloads(12_000), "12k");
        assert_eq!(format_downloads(2_500_000), "2.5M");
    }

    #[test]
    fn apply_downloads_sets_stars_and_meta() {
        let mut row = parse_search(SEARCH).unwrap().remove(0);
        apply_downloads(&mut row, 12_345);
        assert_eq!(row.stars, 12_345);
        assert!(row.meta.contains("12.3k dl/wk"));
        assert!(!row.meta.contains("relevance"));
    }

    #[test]
    fn apply_downloads_appends_on_packument_meta() {
        let mut row = parse_packument("npm:@scope/pkg", PACK).unwrap();
        apply_downloads(&mut row, 900);
        assert_eq!(row.stars, 900);
        assert!(row.meta.ends_with("900 dl/wk"));
    }
}
