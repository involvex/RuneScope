#![forbid(unsafe_code)]

mod github;
mod http;
mod jobs;
mod model;
mod npm;
mod store;
mod ui;
mod view;

use rune::{AppSpec, Latest, TextEdit, Tx};

pub use view::view;

pub const TITLE: &str = "RuneScope";

pub struct State {
    pub nav: usize,
    pub preset: usize,
    pub query: TextEdit,
    pub token: TextEdit,
    pub token_saved: bool,
    pub status: String,
    pub rows: Vec<model::Row>,
    pub watch: Vec<model::Row>,
    pub selected: Option<String>,
    pub show_detail: bool,
    pub booted: bool,
    pub jobs: Latest<jobs::Outcome>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            nav: 0,
            preset: 0,
            query: TextEdit::new(""),
            token: TextEdit::new(""),
            token_saved: false,
            status: "Refresh to search GitHub and npm.".into(),
            rows: Vec::new(),
            watch: Vec::new(),
            selected: None,
            show_detail: false,
            booted: false,
            jobs: Latest::default(),
        }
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

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if !s.booted {
        s.booted = true;
        s.jobs.request(jobs::Job::Boot, jobs::run);
        changed = true;
    }
    if let Some(outcome) = s.jobs.take() {
        jobs::apply(s, outcome);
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
    }
}

#[cfg(target_os = "android")]
pub fn start() {
    rune::App::new(app_spec((390.0, 844.0))).run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
