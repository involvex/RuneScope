//! Hot-patchable panes. Function bodies in this folder reload under `rune dev`.

mod list;
mod settings;

use rune::{El, ScrollSpec, Spring, TextStyle, col, el, row, spacer, text};
use rune_kit::{Button, Kit, Link};

use crate::State;
use crate::model::{
    ActivityWindow, Kind, PRESETS, Row, SortMode, SourceFilter, activity_triggers_fetch,
    github_sort_param,
};

pub use list::row_list;
pub use settings::settings;

/// Body copy, matched to the kit `ui` stop (13/20).
pub const FONT_UI: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
pub const FONT_UI_SEMIBOLD: TextStyle = TextStyle::new(13.0, 600.0).lh(20.0);
/// Titles (cards); same size as the kit `body_medium` stop.
pub const FONT_MD: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
/// Detail-pane title.
pub const FONT_LG: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0);
/// Kind labels, meta lines, captions, status text.
pub const FONT_SMALL: TextStyle = TextStyle::new(11.0, 400.0).lh(16.0);
pub const SPRING: Spring = Spring::new(0.28, 0.0);
/// Cards, inputs, and the detail pane. Chips stay at 4.
pub const RADIUS: f32 = 6.0;
const CHIP_RADIUS: f32 = 4.0;

fn chip_h(compact: bool) -> f32 {
    if compact { 36.0 } else { 28.0 }
}

/// One chip look for presets, source/sort/activity chips, and compact tabs: selected is the
/// raised layer with a phosphor border and pale semibold text; rest text is muted so selection
/// reads first (rest text used to be full phosphor, which inverted the hierarchy).
fn chip_style(k: &Kit, selected: bool, height: f32, radius: f32) -> El {
    el().h(height)
        .px(10.0)
        .center()
        .radius(radius)
        .fill(if selected { k.c.layer_02 } else { k.c.bg_base })
        .border(
            1.0,
            if selected {
                k.c.border_focus
            } else {
                k.c.border_muted
            },
        )
        .motion(SPRING)
}

fn chip_label(k: &Kit, label: &str, selected: bool) -> El {
    text(label)
        .font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI })
        .color(if selected {
            k.c.text_base
        } else {
            k.c.text_muted
        })
}

pub fn nav_item(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    row()
        .key(key)
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(CHIP_RADIUS)
        .fill(if selected {
            k.c.layer_02
        } else {
            k.c.bg_base.alpha(0.0)
        })
        .motion(SPRING)
        .on_press(move |s: &mut State| {
            s.nav = index;
            s.show_detail = false;
        })
        .child(el().w(2.0).h(16.0).radius(1.0).fill(if selected {
            k.c.bg_accent
        } else {
            k.c.border_muted
        }))
        .child(chip_label(k, label, selected))
}

pub fn tab(k: &Kit, label: &str, key: &str, selected: bool, index: usize) -> El {
    chip_style(k, selected, 36.0, CHIP_RADIUS)
        .key(key)
        .grow(1.0)
        .on_press(move |s: &mut State| {
            s.nav = index;
            s.show_detail = false;
        })
        .child(chip_label(k, label, selected))
}

fn chip(k: &Kit, label: &str, key: &str, selected: bool, index: usize, compact: bool) -> El {
    chip_style(k, selected, chip_h(compact), CHIP_RADIUS)
        .key(key)
        .on_press(move |s: &mut State| {
            let changed = s.preset != index;
            s.preset = index;
            s.persist_prefs();
            if changed && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(chip_label(k, label, selected))
}

fn source_chip(
    k: &Kit,
    label: &str,
    key: &str,
    selected: bool,
    filter: SourceFilter,
    compact: bool,
) -> El {
    chip_style(k, selected, chip_h(compact), CHIP_RADIUS)
        .key(key)
        .on_press(move |s: &mut State| {
            let changed = s.source != filter;
            s.source = filter;
            s.persist_prefs();
            if changed && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(chip_label(k, label, selected))
}

fn sort_chip(k: &Kit, label: &str, key: &str, selected: bool, mode: SortMode, compact: bool) -> El {
    chip_style(k, selected, chip_h(compact), CHIP_RADIUS)
        .key(key)
        .on_press(move |s: &mut State| {
            let prev = github_sort_param(s.sort);
            let next = github_sort_param(mode);
            s.sort = mode;
            s.persist_prefs();
            if prev != next && s.nav == 0 {
                s.request_discover();
            }
        })
        .child(chip_label(k, label, selected))
}

fn activity_chip(k: &Kit, window: ActivityWindow, selected: bool, compact: bool) -> El {
    let key = format!("activity-{}", window.label().to_ascii_lowercase());
    chip_style(k, selected, chip_h(compact), CHIP_RADIUS)
        .key(key)
        .on_press(move |s: &mut State| {
            let changed = s.activity != window;
            s.activity = window;
            s.persist_prefs();
            if changed && s.nav == 0 && activity_triggers_fetch(s.source) {
                s.request_discover();
            }
        })
        .child(chip_label(k, window.label(), selected))
}

/// Small muted group caption inside a filter row (desktop only; touch rows stay chip-only).
fn caption(k: &Kit, label: &str) -> El {
    text(label).font(FONT_SMALL).color(k.c.text_faint).w(52.0)
}

pub fn discover(s: &State, k: &Kit, compact: bool) -> El {
    let mut chips = row().gap(6.0);
    for (i, preset) in PRESETS.iter().enumerate() {
        chips = chips.child(chip(
            k,
            preset.label,
            &format!("preset-{i}"),
            s.preset == i,
            i,
            compact,
        ));
    }
    let presets = el()
        .key("presets")
        .w_full()
        .h(chip_h(compact))
        .scroll_x()
        .child(chips);
    let mut filters = row().key("filters").gap(6.0).w_full().center_y();
    if !compact {
        filters = filters.child(caption(k, "Source"));
    }
    filters = filters
        .child(source_chip(
            k,
            "All",
            "source-all",
            s.source == SourceFilter::All,
            SourceFilter::All,
            compact,
        ))
        .child(source_chip(
            k,
            "GitHub",
            "source-github",
            s.source == SourceFilter::Github,
            SourceFilter::Github,
            compact,
        ))
        .child(source_chip(
            k,
            "npm",
            "source-npm",
            s.source == SourceFilter::Npm,
            SourceFilter::Npm,
            compact,
        ));
    if !compact {
        filters = filters.child(el().w(8.0).h(1.0)).child(caption(k, "Sort"));
    } else {
        filters = filters.child(el().w(12.0).h(1.0));
    }
    filters = filters
        .child(sort_chip(
            k,
            "Updated",
            "sort-updated",
            s.sort == SortMode::Updated,
            SortMode::Updated,
            compact,
        ))
        .child(sort_chip(
            k,
            "Stars",
            "sort-stars",
            s.sort == SortMode::Stars,
            SortMode::Stars,
            compact,
        ))
        .child(sort_chip(
            k,
            "Name",
            "sort-name",
            s.sort == SortMode::Name,
            SortMode::Name,
            compact,
        ));
    let mut activity = row().key("activity").gap(6.0).w_full().center_y();
    if !compact {
        activity = activity.child(caption(k, "Activity"));
    }
    activity = activity
        .child(activity_chip(
            k,
            ActivityWindow::Days7,
            s.activity == ActivityWindow::Days7,
            compact,
        ))
        .child(activity_chip(
            k,
            ActivityWindow::Days14,
            s.activity == ActivityWindow::Days14,
            compact,
        ))
        .child(activity_chip(
            k,
            ActivityWindow::Days30,
            s.activity == ActivityWindow::Days30,
            compact,
        ))
        .child(activity_chip(
            k,
            ActivityWindow::Days90,
            s.activity == ActivityWindow::Days90,
            compact,
        ))
        .child(activity_chip(
            k,
            ActivityWindow::Any,
            s.activity == ActivityWindow::Any,
            compact,
        ));
    col()
        .w_full()
        .h_full()
        .gap(12.0)
        .child(presets)
        .child(filters)
        .child(activity)
        .child(row_list(s, k, true))
}

pub fn watchlist(s: &State, k: &Kit, compact: bool) -> El {
    let mut filters = row().key("watch-filters").gap(6.0).w_full().center_y();
    if !compact {
        filters = filters.child(caption(k, "Source"));
    }
    filters = filters
        .child(source_chip(
            k,
            "All",
            "source-all",
            s.source == SourceFilter::All,
            SourceFilter::All,
            compact,
        ))
        .child(source_chip(
            k,
            "GitHub",
            "source-github",
            s.source == SourceFilter::Github,
            SourceFilter::Github,
            compact,
        ))
        .child(source_chip(
            k,
            "npm",
            "source-npm",
            s.source == SourceFilter::Npm,
            SourceFilter::Npm,
            compact,
        ));
    if !compact {
        filters = filters.child(el().w(8.0).h(1.0)).child(caption(k, "Sort"));
    } else {
        filters = filters.child(el().w(12.0).h(1.0));
    }
    filters = filters
        .child(sort_chip(
            k,
            "Updated",
            "sort-updated",
            s.sort == SortMode::Updated,
            SortMode::Updated,
            compact,
        ))
        .child(sort_chip(
            k,
            "Stars",
            "sort-stars",
            s.sort == SortMode::Stars,
            SortMode::Stars,
            compact,
        ))
        .child(sort_chip(
            k,
            "Name",
            "sort-name",
            s.sort == SortMode::Name,
            SortMode::Name,
            compact,
        ));
    col()
        .w_full()
        .h_full()
        .gap(12.0)
        .child(filters)
        .child(row_list(s, k, false))
}

pub fn detail(s: &State, k: &Kit, compact: bool) -> El {
    let row = s.selected.as_ref().and_then(|key| find_row(s, key));
    let mut pane = col()
        .key("detail")
        .w(if compact { 0.0 } else { 340.0 })
        .h_full()
        .padding(16.0)
        .gap(10.0)
        .fill(k.c.bg_deep);
    if compact {
        pane = pane.w_full().child(
            Button::new("Back")
                .on_press(|s: &mut State| s.show_detail = false)
                .build(k)
                .key("back"),
        );
    }
    match row {
        Some(row) => {
            pane = pane
                .child(kind_badge(k, row.kind))
                .child(
                    text(row.title.clone())
                        .font(FONT_LG)
                        .color(k.c.text_base)
                        .w_full(),
                )
                .child(
                    text(row.meta.clone())
                        .font(FONT_SMALL)
                        .color(k.c.text_muted)
                        .w_full(),
                );
            if !row.meta.is_empty() {
                pane = pane.child(el().w_full().h(1.0).fill(k.c.border_muted));
            }
            pane = pane.child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(
                        text(row.body.clone())
                            .font(FONT_UI)
                            .color(k.c.text_base)
                            .w_full(),
                    ),
            );
            if !row.url.is_empty() {
                let open = row.url.clone();
                pane = pane.child(Link::new("Open").href(open).build(k).key("open-link"));
            }
        }
        None => {
            pane = pane.child(spacer());
            pane = pane
                .child(text("Nothing selected").font(FONT_MD).color(k.c.text_muted))
                .child(
                    text("Pick a repo or package.")
                        .font(FONT_SMALL)
                        .color(k.c.text_faint),
                );
            pane = pane.child(spacer());
        }
    }
    pane
}

/// Small accent label above the detail title (`GitHub` / `npm`).
fn kind_badge(k: &Kit, kind: Kind) -> El {
    text(kind_label(kind).to_uppercase())
        .font(FONT_SMALL)
        .color(k.c.text_accent)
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
