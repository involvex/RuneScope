use rune::{Color, El, GrowthSpec, ScrollSpec, col, el, row, text};

use crate::jobs::Job;
use crate::model::{Row, toggle_watch};
use crate::store;
use crate::State;

use super::{FONT_UI, FONT_UI_SEMIBOLD, RADIUS, kind_label};

#[derive(Clone, Copy)]
struct Ink {
    accent: Color,
    muted: Color,
    base: Color,
    inverse: Color,
    border: Color,
    fill: Color,
}

/// `discover`: Discover pane (Watch toggle) vs Watchlist pane (Unwatch).
pub fn row_list(s: &State, k: &rune_kit::Kit, discover: bool) -> El {
    let rows = visible(s, discover);
    if rows.is_empty() {
        return col()
            .key("list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(text("No rows yet. Refresh to fetch.").font(FONT_UI).color(k.c.text_muted));
    }
    let ink = Ink {
        accent: k.c.bg_accent,
        muted: k.c.text_muted,
        base: k.c.text_base,
        inverse: k.c.text_inverse,
        border: k.c.border_muted,
        fill: k.c.layer_01,
    };
    let count = rows.len();
    col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(
            col().w_full().growth(GrowthSpec::default()).gap(8.0).virtual_rows(
                count,
                96.0,
                move |s: &State, i| visible(s, discover)[i].key.clone().into(),
                move |s: &State, i| {
                    let row = &visible(s, discover)[i];
                    let watched = s.watch.iter().any(|w| w.key == row.key);
                    card(ink, row, discover, watched)
                },
            ),
        )
}

fn visible(s: &State, discover: bool) -> Vec<Row> {
    if discover { s.visible_rows() } else { s.visible_watch() }
}

fn card(ink: Ink, item: &Row, discover: bool, watched: bool) -> El {
    let key = item.key.clone();
    let select_key = key.clone();
    let mut line = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(kind_label(item.kind)).font(FONT_UI_SEMIBOLD).color(ink.accent))
        .child(text(item.title.clone()).font(FONT_UI_SEMIBOLD).color(ink.base).grow(1.0).truncate())
        .child(
            el()
                .key(format!("notes-{key}"))
                .h(28.0)
                .px(8.0)
                .center()
                .radius(RADIUS)
                .border(1.0, ink.border)
                .on_press(move |s: &mut State| {
                    s.selected = Some(select_key.clone());
                    s.show_detail = true;
                    let found = s.rows.iter().chain(s.watch.iter()).find(|r| r.key == select_key).cloned();
                    if let Some(row) = found {
                        let token_field = s.token.text.clone();
                        s.jobs.request(Job::Detail { row, token_field }, crate::jobs::run);
                    }
                })
                .child(text("Notes").font(FONT_UI).color(ink.base)),
        );
    if discover {
        let watch_key = key.clone();
        let label = if watched { "Watching" } else { "Watch" };
        line = line.child(
            el()
                .key(format!("watch-{key}"))
                .h(28.0)
                .px(8.0)
                .center()
                .radius(RADIUS)
                .fill(if watched { ink.accent } else { ink.fill })
                .border(1.0, if watched { ink.accent } else { ink.border })
                .on_press(move |s: &mut State| {
                    let Some(row) = s.rows.iter().find(|r| r.key == watch_key).cloned() else { return };
                    let now = toggle_watch(&mut s.watch, row);
                    s.status = if now { "Added to the watchlist".into() } else { "Removed from the watchlist".into() };
                    if let Err(err) = store::save_watch(&store::data_dir(), &s.watch) {
                        s.status = format!("Could not save watchlist: {err}");
                    }
                })
                .child(text(label).font(FONT_UI).color(if watched { ink.inverse } else { ink.base })),
        );
    } else {
        let watch_key = key.clone();
        line = line.child(
            el()
                .key(format!("unwatch-{key}"))
                .h(28.0)
                .px(8.0)
                .center()
                .radius(RADIUS)
                .fill(ink.fill)
                .border(1.0, ink.border)
                .on_press(move |s: &mut State| {
                    let Some(row) = s.watch.iter().find(|r| r.key == watch_key).cloned() else { return };
                    let _ = toggle_watch(&mut s.watch, row);
                    s.status = "Removed from the watchlist".into();
                    if let Err(err) = store::save_watch(&store::data_dir(), &s.watch) {
                        s.status = format!("Could not save watchlist: {err}");
                    }
                })
                .child(text("Unwatch").font(FONT_UI).color(ink.base)),
        );
    }
    col()
        .w_full()
        .padding(12.0)
        .gap(4.0)
        .radius(RADIUS)
        .fill(ink.fill)
        .border(1.0, ink.border)
        .child(line)
        .child(text(item.meta.clone()).font(FONT_UI).color(ink.muted))
        .child(text(item.body.clone()).font(FONT_UI).color(ink.base).truncate())
}
