//! GitHub REST: repository search, latest release, and tag fallback.

use crate::http::{Cache, GetError, agent, get};
use crate::model::{
    ActivityWindow, Kind, Row, apply_activity_window, days_ago, form_encode, github_key, github_parts,
    preview,
};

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

#[derive(Deserialize)]
struct GhTag {
    name: String,
}

pub fn search(
    cache: &mut Cache,
    token: &str,
    qualifiers: &str,
    extra: &str,
    sort: &str,
    activity: ActivityWindow,
) -> Result<(Vec<Row>, Option<u32>), String> {
    let mut q = qualifiers.trim().to_string();
    let extra = extra.trim();
    if !extra.is_empty() {
        q.push(' ');
        q.push_str(extra);
    }
    apply_activity_window(&mut q, activity, days_ago);
    let sort = if sort == "stars" { "stars" } else { "updated" };
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort={sort}&order=desc&per_page=20",
        form_encode(&q)
    );
    let fetched = get(&agent(), cache, &url, &gh_headers(token)).map_err(|e| e.to_string())?;
    let rows = parse_search(&fetched.body).map_err(|e| format!("GitHub search: {e}"))?;
    Ok((rows, fetched.remaining))
}

/// Latest release (or tag fallback), plus GitHub rate-limit remaining when reported.
pub fn release(cache: &mut Cache, token: &str, key: &str) -> Result<(Row, Option<u32>), String> {
    let (owner, repo) = github_parts(key).ok_or_else(|| "not a GitHub watch key".to_string())?;
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    match get(&agent(), cache, &url, &gh_headers(token)) {
        Ok(fetched) => {
            let row = parse_release(key, &fetched.body).map_err(|e| format!("release: {e}"))?;
            Ok((row, fetched.remaining))
        }
        Err(GetError::Status { status: 404, .. }) => latest_tag_or_missing(cache, token, key, owner, repo),
        Err(err) => Err(err.to_string()),
    }
}

fn latest_tag_or_missing(
    cache: &mut Cache,
    token: &str,
    key: &str,
    owner: &str,
    repo: &str,
) -> Result<(Row, Option<u32>), String> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/tags?per_page=1");
    match get(&agent(), cache, &url, &gh_headers(token)) {
        Ok(fetched) => {
            let tags = parse_tags(&fetched.body).map_err(|e| format!("tags: {e}"))?;
            let row = match tags.first() {
                Some(tag) => tag_row(key, owner, repo, tag),
                None => missing_release(key, owner, repo),
            };
            Ok((row, fetched.remaining))
        }
        Err(GetError::Status { status: 404, .. }) => Ok((missing_release(key, owner, repo), None)),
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

pub fn parse_tags(body: &str) -> Result<Vec<String>, String> {
    let tags: Vec<GhTag> = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(tags.into_iter().map(|t| t.name).collect())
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

fn tag_row(key: &str, owner: &str, repo: &str, tag: &str) -> Row {
    Row {
        kind: Kind::Github,
        key: key.to_string(),
        title: format!("{owner}/{repo}"),
        meta: format!("tag · {tag}"),
        body: "No GitHub Release; showing the latest tag.".into(),
        url: format!("https://github.com/{owner}/{repo}/tree/{tag}"),
        stars: 0,
        date: String::new(),
    }
}

fn missing_release(key: &str, owner: &str, repo: &str) -> Row {
    Row {
        kind: Kind::Github,
        key: key.to_string(),
        title: format!("{owner}/{repo}"),
        meta: "no GitHub release".into(),
        body: "This repo has no GitHub Release and no tags.".into(),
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
        assert!(row.body.contains("no tags"));
    }

    const TAGS: &str = r#"[
      { "name": "v1.2.3", "commit": { "sha": "abc", "url": "https://api.github.com" } },
      { "name": "v1.2.2", "commit": { "sha": "def", "url": "https://api.github.com" } }
    ]"#;

    #[test]
    fn parses_tags_newest_first() {
        let tags = parse_tags(TAGS).unwrap();
        assert_eq!(tags, vec!["v1.2.3", "v1.2.2"]);
    }

    #[test]
    fn tag_row_marks_tag_only_repo() {
        let row = tag_row("gh:anoma/rune", "anoma", "rune", "v1.2.3");
        assert_eq!(row.meta, "tag · v1.2.3");
        assert_eq!(row.url, "https://github.com/anoma/rune/tree/v1.2.3");
        assert!(row.body.contains("latest tag"));
    }

    #[test]
    fn empty_tags_parse() {
        assert!(parse_tags("[]").unwrap().is_empty());
    }
}
