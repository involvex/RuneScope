//! npm Registry: relevance search, plus dist-tags and publish times for a watched package.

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

pub fn search(cache: &mut Cache, text: &str) -> Result<Vec<Row>, String> {
    let url = format!(
        "https://registry.npmjs.org/-/v1/search?text={}&size=15",
        form_encode(text)
    );
    let fetched = get(&agent(), cache, &url, &npm_headers()).map_err(|e| e.to_string())?;
    parse_search(&fetched.body).map_err(|e| format!("npm search: {e}"))
}

pub fn package(cache: &mut Cache, key: &str) -> Result<Row, String> {
    let name = npm_name(key).ok_or_else(|| "not an npm watch key".to_string())?;
    let url = format!("https://registry.npmjs.org/{}", encode_npm_name(name));
    match get(&agent(), cache, &url, &npm_headers()) {
        Ok(fetched) => parse_packument(key, &fetched.body).map_err(|e| format!("packument: {e}")),
        Err(GetError::TooLarge) => latest_only(cache, key, name),
        Err(err) => Err(err.to_string()),
    }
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
    let when = doc.time.get(&latest).or_else(|| doc.time.get("modified")).map(|t| t.chars().take(10).collect::<String>()).unwrap_or_default();
    let next = doc.dist_tags.get("next").map(|v| format!(" · next {v}")).unwrap_or_default();
    Ok(Row {
        kind: Kind::Npm,
        key: key.to_string(),
        title: name.clone(),
        meta: format!("latest {latest}{next} · {when} · relevance is not publish order"),
        body: preview(&doc.description.unwrap_or_default(), 8, 320),
        url: format!("https://www.npmjs.com/package/{name}"),
        stars: 0,
        date: when,
    })
}

fn pkg_row(pkg: NpmPkg) -> Row {
    let when = pkg.date.unwrap_or_default().chars().take(10).collect::<String>();
    let url = pkg.links.and_then(|l| l.npm).unwrap_or_else(|| format!("https://www.npmjs.com/package/{}", pkg.name));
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
}
