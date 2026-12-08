//! GitHub REST: repository search and the latest release.

use crate::http::{Cache, GetError, agent, get};
use crate::model::{Kind, Row, days_ago, form_encode, github_key, github_parts, preview};

use serde::Deserialize;

#[derive(Deserialize)]
struct SearchResp {
    items: Vec<GhRepo>,
}

#[derive(Deserialize)]
struct GhRepo {
    full_name: String,
    html_url: String,
    description: Option<String>,
    stargazers_count: u64,
    language: Option<String>,
    pushed_at: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
}

pub fn search(
    cache: &mut Cache,
    token: &str,
    qualifiers: &str,
    extra: &str,
    sort: &str,
) -> Result<Vec<Row>, String> {
    let mut q = qualifiers.trim().to_string();
    let extra = extra.trim();
    if !extra.is_empty() {
        q.push(' ');
        q.push_str(extra);
    }
    q.push_str(" pushed:>=");
    q.push_str(&days_ago(14));
    let sort = if sort == "stars" { "stars" } else { "updated" };
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort={sort}&order=desc&per_page=20",
        form_encode(&q)
    );
    let fetched = get(&agent(), cache, &url, &gh_headers(token)).map_err(|e| e.to_string())?;
    parse_search(&fetched.body).map_err(|e| format!("GitHub search: {e}"))
}

pub fn release(cache: &mut Cache, token: &str, key: &str) -> Result<Row, String> {
    let (owner, repo) = github_parts(key).ok_or_else(|| "not a GitHub watch key".to_string())?;
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    match get(&agent(), cache, &url, &gh_headers(token)) {
        Ok(fetched) => parse_release(key, &fetched.body).map_err(|e| format!("release: {e}")),
        Err(GetError::Status { status: 404, .. }) => Ok(missing_release(key, owner, repo)),
        Err(err) => Err(err.to_string()),
    }
}

pub fn parse_search(body: &str) -> Result<Vec<Row>, String> {
    let parsed: SearchResp = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(parsed.items.into_iter().map(repo_row).collect())
}

pub fn parse_release(key: &str, body: &str) -> Result<Row, String> {
    let rel: GhRelease = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let (owner, repo) = github_parts(key).unwrap_or(("?", "?"));
    let when = rel.published_at.as_deref().unwrap_or("").chars().take(10).collect::<String>();
    let title = format!("{owner}/{repo}");
    let name = rel.name.unwrap_or_else(|| rel.tag_name.clone());
    Ok(Row {
        kind: Kind::Github,
        key: key.to_string(),
        title,
        meta: format!("{} · {name}", if when.is_empty() { rel.tag_name.clone() } else { when.clone() }),
        body: preview(rel.body.as_deref().unwrap_or(""), 12, 480),
        url: rel.html_url,
        stars: 0,
        date: when,
    })
}

fn repo_row(repo: GhRepo) -> Row {
    let when = repo.pushed_at.unwrap_or_default().chars().take(10).collect::<String>();
    let lang = repo.language.unwrap_or_else(|| "—".into());
    Row {
        kind: Kind::Github,
        key: github_key(&repo.full_name),
        title: repo.full_name,
        meta: format!("{lang} · {} stars · {when}", repo.stargazers_count),
        body: repo.description.unwrap_or_default(),
        url: repo.html_url,
        stars: repo.stargazers_count,
        date: when,
    }
}

fn missing_release(key: &str, owner: &str, repo: &str) -> Row {
    Row {
        kind: Kind::Github,
        key: key.to_string(),
        title: format!("{owner}/{repo}"),
        meta: "no GitHub release".into(),
        body: "This repo has no GitHub Release. Tags may still exist.".into(),
        url: format!("https://github.com/{owner}/{repo}"),
        stars: 0,
        date: String::new(),
    }
}

fn gh_headers(token: &str) -> Vec<(String, String)> {
    let mut headers = vec![
        ("User-Agent".into(), "RuneScope".into()),
        ("Accept".into(), "application/vnd.github+json".into()),
        ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
    ];
    let token = token.trim();
    if !token.is_empty() {
        headers.push(("Authorization".into(), format!("Bearer {token}")));
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = r#"{
      "items": [{
        "full_name": "anoma/rune",
        "html_url": "https://github.com/anoma/rune",
        "description": "native UI",
        "stargazers_count": 12,
        "language": "Rust",
        "pushed_at": "2026-12-01T00:00:00Z"
      }]
    }"#;

    const RELEASE: &str = r#"{
      "tag_name": "v0.1.0",
      "name": "First",
      "body": "hello\nworld",
      "published_at": "2026-12-02T12:00:00Z",
      "html_url": "https://github.com/anoma/rune/releases/tag/v0.1.0"
    }"#;

    #[test]
    fn parses_search_item() {
        let rows = parse_search(SEARCH).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, "gh:anoma/rune");
        assert_eq!(rows[0].meta, "Rust · 12 stars · 2026-12-01");
        assert_eq!(rows[0].body, "native UI");
    }

    #[test]
    fn parses_release_notes() {
        let row = parse_release("gh:anoma/rune", RELEASE).unwrap();
        assert_eq!(row.meta, "2026-12-02 · First");
        assert_eq!(row.body, "hello\nworld");
    }

    #[test]
    fn missing_release_is_a_row() {
        let row = missing_release("gh:anoma/rune", "anoma", "rune");
        assert_eq!(row.meta, "no GitHub release");
    }
}
