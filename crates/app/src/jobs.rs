//! Background fetches on a multi-slot `Latest` queue.
//! Discover/boot, Watchlist, Detail, and token jobs each keep their own slot so they do not cancel each other.
//! Workers share one locked HTTP ETag cache per `cache.json` path. Blocking IO stays off the UI thread;
//! `apply` lands results on the UI thread.

use rune::{Latest, Waker};

use crate::http::{self, Cache};
use crate::model::{
    ActivityWindow, Kind, PRESETS, Row, SortMode, SourceFilter, github_sort_param, merge_kept,
};
use crate::store;
use crate::{github, npm};

/// Four independent latest-wins slots (shared worker pool underneath).
pub struct Jobs {
    discover: Latest<Outcome>,
    watch: Latest<Outcome>,
    detail: Latest<Outcome>,
    token: Latest<Outcome>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            discover: Latest::default(),
            watch: Latest::default(),
            detail: Latest::default(),
            token: Latest::default(),
        }
    }
}

impl Jobs {
    pub fn set_waker(&self, waker: Waker) {
        self.discover.set_waker(waker.clone());
        self.watch.set_waker(waker.clone());
        self.detail.set_waker(waker.clone());
        self.token.set_waker(waker);
    }

    pub fn request(&self, job: Job, run: fn(Job) -> Outcome) {
        match &job {
            Job::Boot | Job::Discover { .. } => self.discover.request(job, run),
            Job::RefreshWatch { .. } => self.watch.request(job, run),
            Job::Detail { .. } => self.detail.request(job, run),
            Job::SaveToken { .. } | Job::ClearToken => self.token.request(job, run),
        }
    }

    /// One ready outcome, prefer discover → watch → detail → token.
    pub fn take(&self) -> Option<Outcome> {
        self.discover
            .take()
            .or_else(|| self.watch.take())
            .or_else(|| self.detail.take())
            .or_else(|| self.token.take())
    }

    pub fn is_pending(&self) -> bool {
        self.discover.is_pending()
            || self.watch.is_pending()
            || self.detail.is_pending()
            || self.token.is_pending()
    }

    #[cfg(test)]
    pub fn discover_pending(&self) -> bool {
        self.discover.is_pending()
    }

    #[cfg(test)]
    pub fn watch_pending(&self) -> bool {
        self.watch.is_pending()
    }
}

#[derive(Clone)]
pub enum Job {
    Boot,
    Discover {
        preset: usize,
        query: String,
        token_field: String,
        sort: SortMode,
        source: SourceFilter,
        activity: ActivityWindow,
    },
    RefreshWatch { items: Vec<Row>, token_field: String },
    Detail { row: Row, token_field: String },
    SaveToken { token: String },
    ClearToken,
}

pub enum Outcome {
    Boot {
        watch: Vec<Row>,
        token_saved: bool,
        prefs: store::Prefs,
    },
    Rows { rows: Vec<Row>, status: String },
    Watch { watch: Vec<Row>, status: String },
    Detail { row: Row, status: String },
    Token { saved: bool, status: String },
}

pub fn run(job: Job) -> Outcome {
    let dir = store::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    match job {
        Job::Boot => {
            let watch = store::load_watch(&dir);
            let prefs = store::load_prefs(&dir);
            let token_saved = store::token_present(&dir);
            Outcome::Boot { watch, token_saved, prefs }
        }
        Job::Discover { preset, query, token_field, sort, source, activity } => {
            discover(&dir, preset, &query, &token_field, sort, source, activity)
        }
        Job::RefreshWatch { items, token_field } => refresh(&dir, items, &token_field),
        Job::Detail { row, token_field } => detail(&dir, row, &token_field),
        Job::SaveToken { token } => {
            let token = token.trim().to_string();
            if token.is_empty() {
                Outcome::Token {
                    saved: store::token_present(&dir),
                    status: "Nothing to save. Use Clear token to remove a saved token.".into(),
                }
            } else {
                match store::write_token(&dir, &token) {
                    Ok(()) => Outcome::Token { saved: true, status: "Token saved on this device.".into() },
                    Err(err) => Outcome::Token {
                        saved: store::token_present(&dir),
                        status: format!("Could not save token: {err}"),
                    },
                }
            }
        }
        Job::ClearToken => match store::clear_token(&dir) {
            Ok(()) => Outcome::Token { saved: false, status: "Token cleared from this device.".into() },
            Err(err) => Outcome::Token {
                saved: store::token_present(&dir),
                status: format!("Could not clear token: {err}"),
            },
        },
    }
}

fn token_for(dir: &std::path::Path, field: &str) -> String {
    let field = field.trim();
    if field.is_empty() { store::read_token(dir) } else { field.to_string() }
}

/// Which registries Discover should hit for a source chip.
pub fn discover_legs(source: SourceFilter) -> (bool, bool) {
    match source {
        SourceFilter::All => (true, true),
        SourceFilter::Github => (true, false),
        SourceFilter::Npm => (false, true),
    }
}

fn discover(
    dir: &std::path::Path,
    preset: usize,
    query: &str,
    token_field: &str,
    sort: SortMode,
    source: SourceFilter,
    activity: ActivityWindow,
) -> Outcome {
    let preset = PRESETS.get(preset).unwrap_or(&PRESETS[0]);
    let mut cache = Cache::load(&store::cache_path(dir));
    let token = token_for(dir, token_field);
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    let (want_github, want_npm) = discover_legs(source);
    let mut github_remaining = None;
    if want_github {
        match github::search(
            &mut cache,
            &token,
            preset.github,
            query,
            github_sort_param(sort),
            activity,
        ) {
            Ok((found, remaining)) => {
                notes.push(format!("{} repos", found.len()));
                github_remaining = remaining;
                rows.extend(found);
            }
            Err(err) => notes.push(format!("GitHub: {err}")),
        }
    }
    if want_npm {
        let npm_text = if query.trim().is_empty() { preset.npm.to_string() } else { query.trim().to_string() };
        match npm::search(&mut cache, &npm_text) {
            Ok(found) => {
                notes.push(format!("{} npm (relevance)", found.len()));
                rows.extend(found);
            }
            Err(err) => notes.push(format!("npm: {err}")),
        }
    }
    let _ = cache.save(&store::cache_path(dir));
    Outcome::Rows {
        rows,
        status: http::with_github_quota(notes.join(" · "), github_remaining),
    }
}

fn refresh(dir: &std::path::Path, items: Vec<Row>, token_field: &str) -> Outcome {
    let mut cache = Cache::load(&store::cache_path(dir));
    let token = token_for(dir, token_field);
    let mut watch = Vec::new();
    let mut failed = 0u32;
    let mut stopped = None;
    let mut github_remaining = None;
    for row in items {
        if stopped.is_some() {
            watch.push(row);
            continue;
        }
        let next = match row.kind {
            Kind::Github => github::release(&mut cache, &token, &row.key),
            Kind::Npm => npm::package(&mut cache, &row.key).map(|r| (r, None)),
        };
        match next {
            Ok((updated, remaining)) => {
                if remaining.is_some() {
                    github_remaining = remaining;
                }
                watch.push(merge_kept(&row, updated));
            }
            Err(err) if err.contains("rate limit") => {
                stopped = Some(err);
                watch.push(row);
            }
            Err(_) => {
                failed += 1;
                watch.push(row);
            }
        }
    }
    let _ = cache.save(&store::cache_path(dir));
    let _ = store::save_watch(dir, &watch);
    let base = match stopped {
        Some(err) => err,
        None if failed == 0 => format!("Refreshed {}", watch.len()),
        None => format!("Refreshed {}, {failed} kept previous", watch.len()),
    };
    Outcome::Watch {
        watch,
        status: http::with_github_quota(base, github_remaining),
    }
}

fn detail(dir: &std::path::Path, row: Row, token_field: &str) -> Outcome {
    let mut cache = Cache::load(&store::cache_path(dir));
    let token = token_for(dir, token_field);
    let result = match row.kind {
        Kind::Github => github::release(&mut cache, &token, &row.key),
        Kind::Npm => npm::package(&mut cache, &row.key).map(|r| (r, None)),
    };
    let _ = cache.save(&store::cache_path(dir));
    match result {
        Ok((updated, remaining)) => {
            let merged = merge_kept(&row, updated);
            let status = http::with_github_quota(merged.meta.clone(), remaining);
            Outcome::Detail { row: merged, status }
        }
        Err(err) => Outcome::Detail { status: err, row },
    }
}

pub fn apply(state: &mut crate::State, outcome: Outcome) {
    match outcome {
        Outcome::Boot { watch, token_saved, prefs } => {
            let refresh_watch = !watch.is_empty();
            state.watch = watch;
            state.token_saved = token_saved;
            state.source = prefs.source;
            state.sort = prefs.sort;
            state.activity = prefs.activity;
            state.preset = prefs.preset.min(PRESETS.len().saturating_sub(1));
            state.query = rune::TextEdit::new(prefs.query);
            state.saved_query = state.query.text.clone();
            // Prefs are restored; Discover and Watch refresh use separate slots when online.
            // Manual Refresh / chips stay ungated. UNKNOWN stays optimistic (not offline).
            // Offline Boot defers those queues until `on_network_change` sees online again.
            if state.network_offline {
                state.boot_fetch_deferred = true;
                state.status = "Offline — will refresh when connected.".into();
            } else {
                state.boot_fetch_deferred = false;
                state.request_discover();
                if refresh_watch {
                    state.request_watch_refresh();
                }
            }
        }
        Outcome::Rows { rows, status } => {
            state.rows = rows;
            state.status = status;
        }
        Outcome::Watch { watch, status } => {
            state.watch = watch;
            state.status = status;
        }
        Outcome::Detail { row, status } => {
            replace_row(&mut state.rows, &row);
            replace_row(&mut state.watch, &row);
            state.selected = Some(row.key.clone());
            state.show_detail = true;
            state.status = status;
        }
        Outcome::Token { saved, status } => {
            state.token_saved = saved;
            // Wipe the field after a successful save or clear so the secret isn't left on screen.
            if saved || status.starts_with("Token cleared") {
                state.token.replace_text("");
            }
            state.status = status;
        }
    }
}

fn replace_row(rows: &mut [Row], row: &Row) {
    if let Some(slot) = rows.iter_mut().find(|r| r.key == row.key) {
        *slot = row.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_legs_follow_source_chip() {
        assert_eq!(discover_legs(SourceFilter::All), (true, true));
        assert_eq!(discover_legs(SourceFilter::Github), (true, false));
        assert_eq!(discover_legs(SourceFilter::Npm), (false, true));
    }

    #[test]
    fn clear_token_job_reports_cleared() {
        let outcome = run(Job::ClearToken);
        match outcome {
            Outcome::Token { saved, status } => {
                assert!(!saved);
                assert!(status.contains("cleared"));
            }
            _ => panic!("expected Token outcome"),
        }
    }

    #[test]
    fn save_token_empty_keeps_existing_message() {
        let outcome = run(Job::SaveToken { token: "  ".into() });
        match outcome {
            Outcome::Token { status, .. } => {
                assert!(status.contains("Clear token"));
            }
            _ => panic!("expected Token outcome"),
        }
    }

    #[test]
    fn slots_keep_discover_and_watch_independent() {
        let jobs = Jobs::default();
        jobs.request(
            Job::Discover {
                preset: 0,
                query: String::new(),
                token_field: String::new(),
                sort: SortMode::Updated,
                source: SourceFilter::All,
                activity: ActivityWindow::Days14,
            },
            run,
        );
        jobs.request(
            Job::RefreshWatch {
                items: Vec::new(),
                token_field: String::new(),
            },
            run,
        );
        assert!(jobs.discover_pending());
        assert!(jobs.watch_pending());
        assert!(jobs.is_pending());
    }
}
