use rune::{Color, El, ScrollSpec, col, el, row, spacer, text};
use rune_kit::Button;

use crate::State;
use crate::jobs::Job;
use crate::model::{Row, toggle_watch};
use crate::store;

use super::{FONT_MD, FONT_SMALL, FONT_UI, RADIUS, kind_label};

#[derive(Clone, Copy)]
struct Ink {
    accent: Color,
    muted: Color,
    base: Color,
    inverse: Color,
    selected_fill: Color,
    selected_border: Color,
    rest_fill: Color,
    rest_border: Color,
    watch_fill: Color,
}

/// `discover`: Discover pane (Watch toggle) vs Watchlist pane (Unwatch).
pub fn row_list(s: &State, k: &rune_kit::Kit, discover: bool) -> El {
    let rows = visible(s, discover);
    if rows.is_empty() {
        return empty_state(s, k, discover);
    }
    let ink = Ink {
        accent: k.c.text_accent,
        muted: k.c.text_muted,
        base: k.c.text_base,
        inverse: k.c.text_inverse,
        selected_fill: k.c.layer_02,
        selected_border: k.c.border_focus,
        rest_fill: k.c.layer_01,
        rest_border: k.c.border_muted,
        watch_fill: k.c.layer_02,
    };
    let today = today_iso();
    let mut stack = col().w_full().gap(10.0);
    for row in &rows {
        let watched = s.watch.iter().any(|w| w.key == row.key);
        let selected = s.selected.as_deref() == Some(row.key.as_str());
        stack = stack.child(card(ink, row, discover, watched, selected, &today));
    }
    col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(stack)
}

/// Centred placeholder keyed off state already in hand: fetch in flight, idle Discover, or an
/// empty watchlist. Discover's idle state offers the same fetch as the toolbar Refresh button.
/// Children carry keys: this pane swaps with card lists under the same `list` key, and unkeyed
/// placeholders would be positionally reused as cards (breaking hit-testing after a nav tap).
fn empty_state(s: &State, k: &rune_kit::Kit, discover: bool) -> El {
    let mut body = col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(24.0)
        .center()
        .gap(6.0)
        .child(spacer().key("empty-top"));
    if s.jobs.is_pending() {
        body = body.child(
            text("Fetching…")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("empty-text"),
        );
    } else if discover {
        body = body
            .child(
                text("No rows yet")
                    .font(FONT_MD)
                    .color(k.c.text_base)
                    .key("empty-title"),
            )
            .child(
                text("Press Refresh to fetch, or pick a preset above.")
                    .font(FONT_SMALL)
                    .color(k.c.text_muted)
                    .key("empty-hint"),
            )
            .child(
                Button::new("Refresh")
                    .on_press(|s: &mut State| s.request_discover())
                    .build(k)
                    .key("empty-refresh"),
            );
    } else {
        body = body
            .child(
                text("Nothing watched yet")
                    .font(FONT_MD)
                    .color(k.c.text_base)
                    .key("empty-title"),
            )
            .child(
                text("Tap Watch on any repo or package to keep it here.")
                    .font(FONT_SMALL)
                    .color(k.c.text_muted)
                    .key("empty-hint"),
            );
    }
    body.child(spacer().key("empty-bottom"))
}

fn visible(s: &State, discover: bool) -> Vec<Row> {
    if discover {
        s.visible_rows()
    } else {
        s.visible_watch()
    }
}

fn card(ink: Ink, item: &Row, discover: bool, watched: bool, selected: bool, today: &str) -> El {
    let key = item.key.clone();
    let select_key = key.clone();
    let meta = shorten_meta(&item.meta, today);

    let mut body = col()
        .key(format!("notes-{key}"))
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .on_press(move |s: &mut State| {
            s.selected = Some(select_key.clone());
            s.show_detail = true;
            let found = s
                .rows
                .iter()
                .chain(s.watch.iter())
                .find(|r| r.key == select_key)
                .cloned();
            if let Some(row) = found {
                let token_field = s.token.text.clone();
                s.jobs
                    .request(Job::Detail { row, token_field }, crate::jobs::run);
            }
        })
        .child(
            text(kind_label(item.kind))
                .font(FONT_SMALL)
                .color(ink.accent),
        )
        .child(
            text(item.title.clone())
                .font(FONT_MD)
                .color(ink.base)
                .w_full()
                .truncate(),
        )
        .child(
            text(meta)
                .font(FONT_SMALL)
                .color(ink.muted)
                .w_full()
                .truncate(),
        );
    if !item.body.trim().is_empty() {
        body = body.child(
            text(item.body.clone())
                .font(FONT_UI)
                .color(ink.muted)
                .w_full()
                .max_lines(2),
        );
    }

    let mut line = row().w_full().gap(8.0).center_y().child(body);
    if discover {
        let watch_key = key.clone();
        let label = if watched { "Watching" } else { "Watch" };
        line = line.child(
            el().key(format!("watch-{key}"))
                .h(36.0)
                .px(12.0)
                .center()
                .radius(RADIUS)
                .fill(if watched { ink.accent } else { ink.watch_fill })
                .border(1.0, if watched { ink.accent } else { ink.rest_border })
                .on_press(move |s: &mut State| {
                    let Some(row) = s.rows.iter().find(|r| r.key == watch_key).cloned() else {
                        return;
                    };
                    let now = toggle_watch(&mut s.watch, row);
                    s.status = if now {
                        "Added to the watchlist".into()
                    } else {
                        "Removed from the watchlist".into()
                    };
                    if let Err(err) = store::save_watch(&store::data_dir(), &s.watch) {
                        s.status = format!("Could not save watchlist: {err}");
                    }
                })
                .child(text(label).font(FONT_UI).color(if watched {
                    ink.inverse
                } else {
                    ink.base
                })),
        );
    } else {
        let watch_key = key.clone();
        line = line.child(
            el().key(format!("unwatch-{key}"))
                .h(36.0)
                .px(12.0)
                .center()
                .radius(RADIUS)
                .fill(ink.watch_fill)
                .border(1.0, ink.rest_border)
                .on_press(move |s: &mut State| {
                    let Some(row) = s.watch.iter().find(|r| r.key == watch_key).cloned() else {
                        return;
                    };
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
        .key(format!("card-{key}"))
        .w_full()
        .padding(14.0)
        .gap(4.0)
        .radius(RADIUS)
        .fill(if selected {
            ink.selected_fill
        } else {
            ink.rest_fill
        })
        .border(
            1.0,
            if selected {
                ink.selected_border
            } else {
                ink.rest_border
            },
        )
        .child(line)
}

/// Rewrite a trailing `YYYY-MM-DD` in `meta` for the list: `today`, `Nd`, or `Mon D`.
pub fn shorten_meta(meta: &str, today: &str) -> String {
    let Some((prefix, date)) = meta.rsplit_once(" · ") else {
        return meta.to_string();
    };
    if date.len() != 10
        || date.as_bytes().get(4) != Some(&b'-')
        || date.as_bytes().get(7) != Some(&b'-')
    {
        return meta.to_string();
    }
    let Some(short) = format_day(date, today) else {
        return meta.to_string();
    };
    format!("{prefix} · {short}")
}

fn format_day(date: &str, today: &str) -> Option<String> {
    let (y, m, d) = parse_ymd(date)?;
    let (ty, tm, td) = parse_ymd(today)?;
    let days = days_from_civil(y, m, d);
    let today_days = days_from_civil(ty, tm, td);
    let delta = today_days - days;
    if delta == 0 {
        return Some("today".into());
    }
    if (1..=6).contains(&delta) {
        return Some(format!("{delta}d"));
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS.get((m as usize).saturating_sub(1))?;
    Some(format!("{month} {d}"))
}

fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let (y, rest) = s.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    Some((y.parse().ok()?, m.parse().ok()?, d.parse().ok()?))
}

/// Civil date → days since Unix epoch (Howard Hinnant).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe as i64) - 719468
}

fn today_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorten_meta_today_relative_and_calendar() {
        assert_eq!(
            shorten_meta("Rust · 12 stars · 2026-12-13", "2026-12-13"),
            "Rust · 12 stars · today"
        );
        assert_eq!(
            shorten_meta("Rust · 12 stars · 2026-12-10", "2026-12-13"),
            "Rust · 12 stars · 3d"
        );
        assert_eq!(
            shorten_meta("Rust · 12 stars · 2026-11-01", "2026-12-13"),
            "Rust · 12 stars · Nov 1"
        );
        assert_eq!(shorten_meta("no date here", "2026-12-13"), "no date here");
    }
}
