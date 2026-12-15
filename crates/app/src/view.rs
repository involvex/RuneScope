//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use rune::{Cx, El, col, el, row, spacer, text, text_input};
use rune_kit::Button;

use crate::State;
use crate::ui::{self, FONT_MD, FONT_SMALL, FONT_UI, RADIUS};

const TITLEBAR_H: f32 = 28.0;
const TOOLBAR_H: f32 = 50.0;

fn titlebar_h() -> f32 {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        TITLEBAR_H
    } else {
        0.0
    }
}

fn refresh_button(k: &rune_kit::Kit) -> El {
    Button::new("Refresh")
        .on_press(|s: &mut State| {
            if s.nav == 1 {
                s.request_watch_refresh();
            } else {
                s.request_discover();
            }
        })
        .build(k)
        .key("refresh")
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = crate::theme::kit();
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());
    let compact = cx.touch_controls();

    let pending = s.jobs.is_pending();
    let status = if pending {
        "Working…".to_string()
    } else {
        s.status.clone()
    };

    let title_strip = el()
        .key("titlebar")
        .w_full()
        .h(titlebar_h())
        .fill(k.c.bg_deep);

    // One toolbar for both shells: phosphor mark + title, styled search, Refresh. On touch the
    // search drops to its own full-width row under the tab strip (below).
    let search = if compact {
        el().w(0.0).h(0.0)
    } else {
        text_input(&s.query, FONT_UI)
            .key("search")
            .single_line()
            .placeholder("Search repos or packages", k.c.text_faint)
            .w(240.0)
            .h(36.0)
            .px(10.0)
            .radius(RADIUS)
            .border(1.0, k.c.border_muted)
            .on_edit(|s: &mut State| &mut s.query)
    };
    let toolbar = row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(el().size(10.0, 10.0).radius(2.0).fill(k.c.bg_accent))
        .child(text(crate::TITLE).font(FONT_MD).color(k.c.text_base))
        .child(search)
        .child(spacer())
        .child(refresh_button(&k));

    let hairline = el().w_full().h(1.0).fill(k.c.border_muted);

    let sidebar = col()
        .key("sidebar")
        .w(208.0)
        .h_full()
        .padding(8.0)
        .gap(4.0)
        .fill(k.c.bg_base)
        .child(ui::nav_item(&k, "Discover", "nav-discover", s.nav == 0, 0))
        .child(ui::nav_item(&k, "Watchlist", "nav-watch", s.nav == 1, 1))
        .child(ui::nav_item(&k, "Settings", "nav-settings", s.nav == 2, 2));

    let compact_nav = row()
        .key("compact-nav")
        .w_full()
        .gap(6.0)
        .px(12.0)
        .py(8.0)
        .child(ui::tab(&k, "Discover", "nav-discover", s.nav == 0, 0))
        .child(ui::tab(&k, "Watchlist", "nav-watch", s.nav == 1, 1))
        .child(ui::tab(&k, "Settings", "nav-settings", s.nav == 2, 2));

    let compact_search = row().key("compact-search").w_full().px(12.0).pb(8.0).child(
        text_input(&s.query, FONT_UI)
            .key("search")
            .single_line()
            .placeholder("Search repos or packages", k.c.text_faint)
            .w_full()
            .h(36.0)
            .px(10.0)
            .radius(RADIUS)
            .border(1.0, k.c.border_muted)
            .on_edit(|s: &mut State| &mut s.query),
    );

    let screen = match s.nav {
        1 => ui::watchlist(s, &k, compact),
        2 => ui::settings(s, &k),
        _ => ui::discover(s, &k, compact),
    };

    let content = if compact && s.show_detail && s.nav != 2 {
        ui::detail(s, &k, true).key("content")
    } else if compact || s.nav == 2 {
        col()
            .key("content")
            .w_full()
            .h_full()
            .padding(if compact { 16.0 } else { 20.0 })
            .fill(k.c.layer_01)
            .child(screen)
    } else {
        row()
            .key("content")
            .w_full()
            .h_full()
            .child(
                col()
                    .w_full()
                    .h_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .padding(20.0)
                    .fill(k.c.layer_01)
                    .child(screen),
            )
            .child(el().w(1.0).h_full().fill(k.c.border_base))
            .child(ui::detail(s, &k, false))
    };

    let body = if compact {
        col()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(compact_nav)
            .child(compact_search)
            .child(content)
    } else {
        row()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(sidebar)
            .child(el().w(1.0).h_full().fill(k.c.border_muted))
            .child(content)
    };

    // Right slot: phosphor dot while work is in flight, muted dot when idle. The status text
    // itself (fetch counts, rate-limit remaining) is unchanged.
    let status_bar = row()
        .key("status")
        .w_full()
        .h(28.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(
            text(status)
                .font(FONT_SMALL)
                .color(k.c.text_muted)
                .truncate(),
        )
        .child(spacer())
        .child(el().size(8.0, 8.0).radius(4.0).fill(if pending {
            k.c.bg_accent
        } else {
            k.c.border_muted
        }));

    col()
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom_pad)
        .pl(left)
        .fill(k.c.bg_base)
        .child(title_strip)
        .child(toolbar)
        .child(hairline)
        .child(body)
        .child(status_bar)
}
