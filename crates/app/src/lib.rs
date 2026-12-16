#![forbid(unsafe_code)]

mod github;
mod http;
mod jobs;
mod model;
mod npm;
mod store;
mod theme;
mod ui;
mod view;

use rune::{App, AppSpec, NetworkStatus, TextEdit, Tx};

pub use view::view;

pub const TITLE: &str = "RuneScope";

pub struct State {
    pub nav: usize,
    pub preset: usize,
    pub source: model::SourceFilter,
    pub sort: model::SortMode,
    pub activity: model::ActivityWindow,
    pub query: TextEdit,
    /// Last toolbar query written to `prefs.json` (skips redundant per-frame writes).
    pub saved_query: String,
    pub token: TextEdit,
    pub token_saved: bool,
    pub status: String,
    pub rows: Vec<model::Row>,
    pub watch: Vec<model::Row>,
    pub selected: Option<String>,
    pub show_detail: bool,
    pub booted: bool,
    /// True only when the host reports a clear offline path (`NetworkStatus::is_offline`).
    /// `UNKNOWN` stays optimistic online, matching Rune's default.
    pub network_offline: bool,
    /// Boot skipped Discover/Watch because the host was offline; clear after one reconnect retry.
    pub boot_fetch_deferred: bool,
    /// Multi-slot `Latest` queue (Discover/boot, Watch, Detail, token).
    pub jobs: jobs::Jobs,
}

impl Default for State {
    fn default() -> Self {
        Self {
            nav: 0,
            preset: 0,
            source: model::SourceFilter::All,
            sort: model::SortMode::Updated,
            activity: model::ActivityWindow::Days14,
            query: TextEdit::new(""),
            saved_query: String::new(),
            token: TextEdit::new(""),
            token_saved: false,
            status: "Starting…".into(),
            rows: Vec::new(),
            watch: Vec::new(),
            selected: None,
            show_detail: false,
            booted: false,
            network_offline: false,
            boot_fetch_deferred: false,
            jobs: jobs::Jobs::default(),
        }
    }
}

impl State {
    pub fn visible_rows(&self) -> Vec<model::Row> {
        model::filter_sort(&self.rows, self.source, self.sort)
    }

    pub fn visible_watch(&self) -> Vec<model::Row> {
        model::filter_sort(&self.watch, self.source, self.sort)
    }

    pub fn persist_prefs(&mut self) {
        let query = self.query.text.clone();
        let _ = store::save_prefs(
            &store::data_dir(),
            &store::Prefs {
                source: self.source,
                sort: self.sort,
                activity: self.activity,
                preset: self.preset,
                query: query.clone(),
            },
        );
        self.saved_query = query;
    }

    /// Persist prefs when the toolbar query changed since the last write.
    /// `text_input` `on_edit` is only a lens, so typing is flushed from `poll`.
    pub fn persist_query_if_changed(&mut self) {
        if self.query.text != self.saved_query {
            self.persist_prefs();
        }
    }

    /// Queue a Discover fetch that honors the current source / activity chips.
    /// Persists prefs first so the toolbar query survives the next launch.
    pub fn request_discover(&mut self) {
        self.persist_prefs();
        let token_field = self.token.text.clone();
        self.status = "Fetching…".into();
        self.jobs.request(
            jobs::Job::Discover {
                preset: self.preset,
                query: self.query.text.clone(),
                token_field,
                sort: self.sort,
                source: self.source,
                activity: self.activity,
            },
            jobs::run,
        );
    }

    /// Queue a Watchlist refresh for the current bookmarks (same path as toolbar Refresh).
    pub fn request_watch_refresh(&mut self) {
        let token_field = self.token.text.clone();
        self.status = "Fetching…".into();
        self.jobs.request(
            jobs::Job::RefreshWatch {
                items: self.watch.clone(),
                token_field,
            },
            jobs::run,
        );
    }
}

pub fn app_spec(size: (f32, f32)) -> AppSpec<State> {
    let mut spec = AppSpec::new(TITLE, size, State::default, view::view);
    spec.setup = Some(|s, waker| s.jobs.set_waker(waker));
    spec.poll = Some(poll);
    spec
}

pub fn desktop_spec() -> AppSpec<State> {
    app_spec((1100.0, 720.0))
}

/// Spec plus network hook so Boot can skip Discover/Watch when clearly offline,
/// then auto-retry once when connectivity returns.
pub fn app(size: (f32, f32)) -> App<State> {
    App::new(app_spec(size)).on_network_change(on_network_change)
}

pub fn desktop_app() -> App<State> {
    app((1100.0, 720.0))
}

fn on_network_change(s: &mut State, status: NetworkStatus, tx: &mut Tx) {
    let offline = status.is_offline();
    let was_offline = s.network_offline;
    s.network_offline = offline;
    if was_offline && !offline {
        retry_deferred_boot_fetch(s, tx);
    }
}

/// Queue the Discover/Watch Boot would have run, once, after an offline skip.
fn retry_deferred_boot_fetch(s: &mut State, tx: &mut Tx) {
    if !s.boot_fetch_deferred {
        return;
    }
    s.boot_fetch_deferred = false;
    s.request_discover();
    if !s.watch.is_empty() {
        s.request_watch_refresh();
    }
    tx.instant();
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if !s.booted {
        s.booted = true;
        s.jobs.request(jobs::Job::Boot, jobs::run);
        changed = true;
    }
    s.persist_query_if_changed();
    let mut landed = false;
    while let Some(outcome) = s.jobs.take() {
        jobs::apply(s, outcome);
        landed = true;
    }
    if landed {
        tx.instant();
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn shell_renders_toolbar_sidebar_and_content() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("content").is_some());
        assert!(rt.find("refresh").is_some());
        assert!(rt.find("detail").is_some());
        assert!(rt.find("source-all").is_some());
        assert!(rt.find("sort-updated").is_some());
        assert!(rt.find("activity-14d").is_some());
    }

    #[test]
    fn source_filter_hides_other_kinds() {
        use model::{Kind, Row, SourceFilter};
        let mut state = State::default();
        state.rows = vec![
            Row {
                kind: Kind::Github,
                key: "gh:a/b".into(),
                title: "a/b".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 1,
                date: "2026-01-01".into(),
            },
            Row {
                kind: Kind::Npm,
                key: "npm:x".into(),
                title: "x".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 0,
                date: "2026-02-01".into(),
            },
        ];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("source-npm").expect("npm source chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.source, SourceFilter::Npm);
        assert!(rt.state.jobs.is_pending(), "source chip on Discover should refetch");
        assert_eq!(rt.state.status, "Fetching…");
        let visible = rt.state.visible_rows();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].key, "npm:x");
    }

    #[test]
    fn watchlist_source_chip_filters_without_discover() {
        use model::{Kind, Row, SourceFilter};
        let mut state = State::default();
        state.nav = 1;
        state.watch = vec![
            Row {
                kind: Kind::Github,
                key: "gh:a/b".into(),
                title: "a/b".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 1,
                date: "2026-01-01".into(),
            },
            Row {
                kind: Kind::Npm,
                key: "npm:x".into(),
                title: "x".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 0,
                date: "2026-02-01".into(),
            },
        ];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("source-github").expect("github source chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.source, SourceFilter::Github);
        assert!(!rt.state.jobs.is_pending(), "watchlist source chip stays local");
        let visible = rt.state.visible_watch();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].key, "gh:a/b");
    }

    #[test]
    fn activity_chip_refetches_on_discover() {
        use model::ActivityWindow;
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("activity-any").expect("any activity chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.activity, ActivityWindow::Any);
        assert!(rt.state.jobs.is_pending(), "activity chip on Discover should refetch");
        assert_eq!(rt.state.status, "Fetching…");
    }

    #[test]
    fn preset_chip_refetches_on_discover() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert_eq!(rt.state.preset, 0);
        let (x, y) = rt.find("preset-1").expect("second preset chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.preset, 1);
        assert!(rt.state.jobs.is_pending(), "preset chip on Discover should refetch");
        assert_eq!(rt.state.status, "Fetching…");
    }

    #[test]
    fn preset_chip_same_selection_does_not_refetch() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("preset-0").expect("first preset chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.preset, 0);
        assert!(!rt.state.jobs.is_pending(), "re-tapping the active preset stays local");
    }

    #[test]
    fn boot_apply_restores_saved_query_and_queues_discover() {
        use jobs::Outcome;
        use model::{ActivityWindow, SortMode, SourceFilter};
        use store::Prefs;
        let mut state = State::default();
        assert_eq!(state.query.text, "");
        jobs::apply(
            &mut state,
            Outcome::Boot {
                watch: Vec::new(),
                token_saved: false,
                prefs: Prefs {
                    source: SourceFilter::Github,
                    sort: SortMode::Stars,
                    activity: ActivityWindow::Days30,
                    preset: 1,
                    query: "tauri plugin".into(),
                },
            },
        );
        assert_eq!(state.query.text, "tauri plugin");
        assert_eq!(state.saved_query, "tauri plugin");
        assert_eq!(state.source, SourceFilter::Github);
        assert_eq!(state.sort, SortMode::Stars);
        assert_eq!(state.activity, ActivityWindow::Days30);
        assert_eq!(state.preset, 1);
        assert!(state.jobs.discover_pending(), "Boot should queue Discover");
        assert!(!state.jobs.watch_pending(), "empty watchlist skips boot Watch refresh");
        assert_eq!(state.status, "Fetching…");
    }

    #[test]
    fn typing_query_persists_prefs_without_discover() {
        let mut state = State::default();
        assert_eq!(state.saved_query, "");
        state.query = TextEdit::new("phosphor");
        state.persist_query_if_changed();
        assert_eq!(state.saved_query, "phosphor");
        assert_eq!(store::load_prefs(&store::data_dir()).query, "phosphor");
        // Unchanged text does not rewrite (saved_query already matches).
        state.persist_query_if_changed();
        assert_eq!(state.saved_query, "phosphor");
        state.query = TextEdit::new("phosphor green");
        state.persist_query_if_changed();
        assert_eq!(state.saved_query, "phosphor green");
        assert_eq!(store::load_prefs(&store::data_dir()).query, "phosphor green");
    }

    #[test]
    fn boot_queues_discover_and_watch_in_parallel_when_watchlist_nonempty() {
        use jobs::Outcome;
        use model::{ActivityWindow, Kind, Row, SortMode, SourceFilter};
        use store::Prefs;
        let watched = Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: String::new(),
            body: String::new(),
            url: String::new(),
            stars: 1,
            date: "2026-01-01".into(),
        };
        let mut state = State::default();
        jobs::apply(
            &mut state,
            Outcome::Boot {
                watch: vec![watched],
                token_saved: false,
                prefs: Prefs {
                    source: SourceFilter::All,
                    sort: SortMode::Updated,
                    activity: ActivityWindow::Days14,
                    preset: 0,
                    query: String::new(),
                },
            },
        );
        assert_eq!(state.watch.len(), 1);
        assert!(state.jobs.discover_pending(), "Boot should queue Discover");
        assert!(state.jobs.watch_pending(), "non-empty watchlist refreshes in parallel");
        assert_eq!(state.status, "Fetching…");
    }

    #[test]
    fn boot_skips_discover_and_watch_when_offline() {
        use jobs::Outcome;
        use model::{ActivityWindow, Kind, Row, SortMode, SourceFilter};
        use store::Prefs;
        let watched = Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: String::new(),
            body: String::new(),
            url: String::new(),
            stars: 1,
            date: "2026-01-01".into(),
        };
        let mut state = State::default();
        state.network_offline = true;
        jobs::apply(
            &mut state,
            Outcome::Boot {
                watch: vec![watched],
                token_saved: true,
                prefs: Prefs {
                    source: SourceFilter::Npm,
                    sort: SortMode::Name,
                    activity: ActivityWindow::Any,
                    preset: 2,
                    query: "left-pad".into(),
                },
            },
        );
        assert_eq!(state.watch.len(), 1);
        assert!(state.token_saved);
        assert_eq!(state.query.text, "left-pad");
        assert_eq!(state.saved_query, "left-pad");
        assert_eq!(state.source, SourceFilter::Npm);
        assert_eq!(state.sort, SortMode::Name);
        assert_eq!(state.activity, ActivityWindow::Any);
        assert_eq!(state.preset, 2);
        assert!(!state.jobs.discover_pending(), "offline Boot skips Discover");
        assert!(!state.jobs.watch_pending(), "offline Boot skips Watch refresh");
        assert!(!state.jobs.is_pending());
        assert!(state.boot_fetch_deferred, "offline Boot defers fetch until reconnect");
        assert!(state.status.contains("Offline"), "status explains the skip: {}", state.status);
    }

    #[test]
    fn network_change_sets_offline_flag() {
        let mut state = State::default();
        assert!(!state.network_offline);
        on_network_change(&mut state, NetworkStatus::OFFLINE, &mut Tx::default());
        assert!(state.network_offline);
        on_network_change(
            &mut state,
            NetworkStatus::online_with(rune::NetworkKind::Wifi),
            &mut Tx::default(),
        );
        assert!(!state.network_offline);
        // UNKNOWN stays optimistic online (not "clearly offline").
        on_network_change(&mut state, NetworkStatus::UNKNOWN, &mut Tx::default());
        assert!(!state.network_offline);
    }

    #[test]
    fn reconnect_retries_deferred_boot_discover_and_watch() {
        use jobs::Outcome;
        use model::{ActivityWindow, Kind, Row, SortMode, SourceFilter};
        use store::Prefs;
        let watched = Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: String::new(),
            body: String::new(),
            url: String::new(),
            stars: 1,
            date: "2026-01-01".into(),
        };
        let mut state = State::default();
        state.network_offline = true;
        jobs::apply(
            &mut state,
            Outcome::Boot {
                watch: vec![watched],
                token_saved: false,
                prefs: Prefs {
                    source: SourceFilter::All,
                    sort: SortMode::Updated,
                    activity: ActivityWindow::Days14,
                    preset: 0,
                    query: "rune".into(),
                },
            },
        );
        assert!(state.boot_fetch_deferred);
        assert!(!state.jobs.is_pending());

        on_network_change(
            &mut state,
            NetworkStatus::online_with(rune::NetworkKind::Wifi),
            &mut Tx::default(),
        );
        assert!(!state.network_offline);
        assert!(!state.boot_fetch_deferred, "reconnect clears the deferral");
        assert!(state.jobs.discover_pending(), "reconnect queues Discover");
        assert!(state.jobs.watch_pending(), "reconnect queues Watch for bookmarks");
        assert_eq!(state.status, "Fetching…");

        // A second online event must not re-queue (deferral already spent).
        on_network_change(
            &mut state,
            NetworkStatus::online_with(rune::NetworkKind::Cellular),
            &mut Tx::default(),
        );
        // Still pending from the first retry; flag stays clear.
        assert!(!state.boot_fetch_deferred);
    }

    #[test]
    fn reconnect_without_deferred_boot_does_not_fetch() {
        let mut state = State::default();
        state.network_offline = true;
        on_network_change(
            &mut state,
            NetworkStatus::online_with(rune::NetworkKind::Wifi),
            &mut Tx::default(),
        );
        assert!(!state.network_offline);
        assert!(!state.jobs.is_pending(), "no Boot deferral means no auto-fetch");
    }

    #[test]
    fn discover_rows_do_not_queue_watch_refresh() {
        use jobs::Outcome;
        let mut state = State::default();
        jobs::apply(
            &mut state,
            Outcome::Rows {
                rows: Vec::new(),
                status: "ok".into(),
            },
        );
        assert!(!state.jobs.is_pending(), "manual/mid-session Discover stays alone");
        assert_eq!(state.status, "ok");
    }

    #[test]
    fn activity_chip_stays_local_when_source_is_npm() {
        use model::{ActivityWindow, SourceFilter};
        let mut state = State::default();
        state.source = SourceFilter::Npm;
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("activity-30d").expect("30d activity chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.activity, ActivityWindow::Days30);
        assert!(!rt.state.jobs.is_pending(), "npm-only Discover ignores activity for fetch");
    }

    #[test]
    fn name_sort_orders_titles() {
        use model::{Kind, Row, SortMode};
        let mut state = State::default();
        state.rows = vec![
            Row {
                kind: Kind::Github,
                key: "gh:z/z".into(),
                title: "z/z".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 9,
                date: "2026-03-01".into(),
            },
            Row {
                kind: Kind::Npm,
                key: "npm:a".into(),
                title: "a".into(),
                meta: String::new(),
                body: String::new(),
                url: String::new(),
                stars: 1,
                date: "2026-01-01".into(),
            },
        ];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("sort-name").expect("name sort chip");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.sort, SortMode::Name);
        let visible = rt.state.visible_rows();
        assert_eq!(visible[0].title, "a");
        assert_eq!(visible[1].title, "z/z");
    }

    #[test]
    fn touch_shell_stacks_nav_without_sidebar() {
        let mut rt = Runtime::new(State::default(), view::view, (390.0, 844.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.set_touch_controls(true);
        rt.frame(0.0);
        assert!(rt.find("sidebar").is_none());
        assert!(rt.find("compact-nav").is_some());
        assert!(rt.find("content").is_some());
    }

    #[test]
    fn touch_shell_search_under_nav_and_wasm_preset() {
        let mut rt = Runtime::new(State::default(), view::view, (390.0, 844.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.set_touch_controls(true);
        rt.frame(0.0);
        let (_, nav_y) = rt.find("compact-nav").expect("compact-nav");
        let (_, search_y) = rt.find("search").expect("search under nav");
        assert!(search_y > nav_y, "search should sit below compact-nav ({search_y} vs {nav_y})");
        assert!(rt.find("preset-7").is_some(), "Wasm preset stays in the tree for horizontal scroll");
        assert!(rt.find("presets").is_some());
    }

    #[test]
    fn nav_opens_settings() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("nav-settings").expect("settings nav");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, 2);
        assert!(rt.find("settings").is_some());
        assert!(rt.find("token").is_some());
        assert!(rt.find("clear-token").is_none());
    }

    #[test]
    fn settings_shows_clear_when_token_saved() {
        let mut state = State::default();
        state.nav = 2;
        state.token_saved = true;
        state.booted = true; // skip Boot so prefs don't hide the Clear control
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("clear-token").is_some());
        assert!(rt.find("save-token").is_some());
    }

    #[test]
    fn empty_discover_offers_refresh_and_it_fetches() {
        let mut rt = Runtime::new(State::default(), view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("empty-refresh").expect("idle empty Discover offers Refresh");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.jobs.is_pending(), "empty-state Refresh queues Discover");
        assert_eq!(rt.state.status, "Fetching…");
    }

    #[test]
    fn watchlist_unwatch_removes_item() {
        use model::{Kind, Row};
        let mut state = State::default();
        state.watch = vec![Row {
            kind: Kind::Github,
            key: "gh:a/b".into(),
            title: "a/b".into(),
            meta: String::new(),
            body: String::new(),
            url: String::new(),
            stars: 3,
            date: "2026-01-01".into(),
        }];
        let mut rt = Runtime::new(state, view::view, (1100.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("nav-watch").expect("watchlist nav");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, 1);
        let (x, y) = rt.find("unwatch-gh:a/b").expect("unwatch control");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.watch.is_empty());
    }
}

#[cfg(target_os = "android")]
pub fn start() {
    app((390.0, 844.0)).run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
