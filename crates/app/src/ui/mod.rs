//! Hot-patchable panes. Function bodies in this folder reload under `rune dev`.

mod list;
mod settings;

use rune::{El, ScrollSpec, Spring, TextStyle, col, el, row, text};
use rune_kit::{Button, Kit, Link};

use crate::model::{
    ActivityWindow, Kind, PRESETS, Row, SortMode, SourceFilter, activity_triggers_fetch, github_sort_param,
};
use crate::State;

pub use list::row_list;
pub use settings::settings;

pub const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
pub const FONT_UI_SEMIBOLD: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
pub const FONT_MD: TextStyle = TextStyle::new(14.0, 600.0).lh(19.0).tracking(-0.05);
pub const SPRING: Spring = Spring::new(0.28, 0.0);
pub const RADIUS: f32 = 2.0;

pub fn nav_item(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    let bg = if selected { k.c.layer_01 } else { k.c.bg_base.alpha(0.0) };
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(RADIUS)
        .fill(bg)
        .motion(SPRING)
        .on_press(move |s: &mut State| {
            s.nav = index;
            s.show_detail = false;
        })
        .child(el().size(8.0, 8.0).radius(4.0).fill(if selected { k.c.bg_accent } else { k.c.border_base }))
        .child(text(label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(if selected { k.c.text_base } else { k.c.text_muted }))
}

pub fn chip(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    el()
        .key(key)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(RADIUS)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(1.0, if selected { k.c.border_focus } else { k.c.border_muted })
        .on_press(move |s: &mut State| {
            let changed = s.preset != index;
            s.preset = index;
            s.persist_prefs();
            if changed && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(text(label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(k.c.text_base))
}

fn source_chip(k: &Kit, label: &str, key: &str, selected: bool, filter: SourceFilter) -> El {
    el()
        .key(key)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(RADIUS)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(1.0, if selected { k.c.border_focus } else { k.c.border_muted })
        .on_press(move |s: &mut State| {
            let changed = s.source != filter;
            s.source = filter;
            s.persist_prefs();
            if changed && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(text(label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(k.c.text_base))
}

fn sort_chip(k: &Kit, label: &str, key: &str, selected: bool, mode: SortMode) -> El {
    el()
        .key(key)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(RADIUS)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(1.0, if selected { k.c.border_focus } else { k.c.border_muted })
        .on_press(move |s: &mut State| {
            let prev = github_sort_param(s.sort);
            let next = github_sort_param(mode);
            s.sort = mode;
            s.persist_prefs();
            if prev != next && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(text(label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(k.c.text_base))
}

fn activity_chip(k: &Kit, window: ActivityWindow, selected: bool) -> El {
    let key = format!("activity-{}", window.label().to_ascii_lowercase());
    el()
        .key(key)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(RADIUS)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(1.0, if selected { k.c.border_focus } else { k.c.border_muted })
        .on_press(move |s: &mut State| {
            let changed = s.activity != window;
            s.activity = window;
            s.persist_prefs();
            if changed && s.nav == 0 && activity_triggers_fetch(s.source) {
                s.request_discover();
            }
        })
        .child(text(window.label()).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(k.c.text_base))
}

pub fn discover(s: &State, k: &Kit) -> El {
    let mut chips = row().gap(6.0).w_full();
    for (i, preset) in PRESETS.iter().enumerate() {
        chips = chips.child(chip(k, preset.label, &format!("preset-{i}"), s.preset == i, i));
    }
    let filters = row()
        .key("filters")
        .gap(6.0)
        .w_full()
        .child(source_chip(k, "All", "source-all", s.source == SourceFilter::All, SourceFilter::All))
        .child(source_chip(k, "GitHub", "source-github", s.source == SourceFilter::Github, SourceFilter::Github))
        .child(source_chip(k, "npm", "source-npm", s.source == SourceFilter::Npm, SourceFilter::Npm))
        .child(el().w(12.0).h(1.0))
        .child(sort_chip(k, "Updated", "sort-updated", s.sort == SortMode::Updated, SortMode::Updated))
        .child(sort_chip(k, "Stars", "sort-stars", s.sort == SortMode::Stars, SortMode::Stars))
        .child(sort_chip(k, "Name", "sort-name", s.sort == SortMode::Name, SortMode::Name));
    let activity = row()
        .key("activity")
        .gap(6.0)
        .w_full()
        .child(activity_chip(k, ActivityWindow::Days7, s.activity == ActivityWindow::Days7))
        .child(activity_chip(k, ActivityWindow::Days14, s.activity == ActivityWindow::Days14))
        .child(activity_chip(k, ActivityWindow::Days30, s.activity == ActivityWindow::Days30))
        .child(activity_chip(k, ActivityWindow::Days90, s.activity == ActivityWindow::Days90))
        .child(activity_chip(k, ActivityWindow::Any, s.activity == ActivityWindow::Any));
    col()
        .w_full()
        .h_full()
        .gap(12.0)
        .child(text("Discover").font(FONT_MD).color(k.c.text_base))
        .child(text("Preset chips refetch. Source chips skip the other registry. Activity chips set GitHub pushed:>= (Any drops it). Sort follows the chip; npm search stays relevance-ranked, then Stars uses weekly downloads; Name sorts locally. The search box is saved as you type.").font(FONT_UI).color(k.c.text_muted))
        .child(chips)
        .child(filters)
        .child(activity)
        .child(row_list(s, k, true))
}

pub fn watchlist(s: &State, k: &Kit) -> El {
    let filters = row()
        .key("watch-filters")
        .gap(6.0)
        .w_full()
        .child(source_chip(k, "All", "source-all", s.source == SourceFilter::All, SourceFilter::All))
        .child(source_chip(k, "GitHub", "source-github", s.source == SourceFilter::Github, SourceFilter::Github))
        .child(source_chip(k, "npm", "source-npm", s.source == SourceFilter::Npm, SourceFilter::Npm))
        .child(el().w(12.0).h(1.0))
        .child(sort_chip(k, "Updated", "sort-updated", s.sort == SortMode::Updated, SortMode::Updated))
        .child(sort_chip(k, "Stars", "sort-stars", s.sort == SortMode::Stars, SortMode::Stars))
        .child(sort_chip(k, "Name", "sort-name", s.sort == SortMode::Name, SortMode::Name));
    col()
        .w_full()
        .h_full()
        .gap(12.0)
        .child(text("Watchlist").font(FONT_MD).color(k.c.text_base))
        .child(text("Refresh loads GitHub releases and npm dist-tags. A repo with only tags shows the latest tag.").font(FONT_UI).color(k.c.text_muted))
        .child(filters)
        .child(row_list(s, k, false))
}

pub fn detail(s: &State, k: &Kit, compact: bool) -> El {
    let row = s.selected.as_ref().and_then(|key| find_row(s, key));
    let (title, meta, body, url) = match row {
        Some(row) => (row.title.clone(), row.meta.clone(), row.body.clone(), row.url.clone()),
        None => ("Nothing selected".into(), String::new(), "Pick a repo or package.".into(), String::new()),
    };
    let mut pane = col()
        .key("detail")
        .w(if compact { 0.0 } else { 340.0 })
        .h_full()
        .padding(16.0)
        .gap(10.0)
        .fill(k.c.bg_base);
    if compact {
        pane = pane.w_full().child(
            Button::new("Back").on_press(|s: &mut State| s.show_detail = false).build(k).key("back"),
        );
    }
    pane = pane
        .child(text(title).font(FONT_MD).color(k.c.text_base))
        .child(text(meta).font(FONT_UI).color(k.c.text_muted))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(text(body).font(FONT_UI).color(k.c.text_base).w_full()),
        );
    if !url.is_empty() {
        let open = url.clone();
        pane = pane.child(
            Link::new("Open")
                .href(open)
                .build(k)
                .key("open-link"),
        );
    }
    pane
}

fn find_row<'a>(s: &'a State, key: &str) -> Option<&'a Row> {
    s.rows.iter().chain(s.watch.iter()).find(|r| r.key == key)
}

pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Github => "GitHub",
        Kind::Npm => "npm",
    }
}

pub fn tab(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    el()
        .key(key)
        .h(32.0)
        .px(10.0)
        .center()
        .radius(RADIUS)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(1.0, if selected { k.c.border_focus } else { k.c.border_muted })
        .on_press(move |s: &mut State| {
            s.nav = index;
            s.show_detail = false;
        })
        .child(text(label).font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI }).color(k.c.text_base))
}
