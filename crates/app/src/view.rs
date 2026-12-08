//! Hot-patchable shell. Prefer editing function bodies under `rune dev`.

use rune::{Cx, El, col, el, row, spacer, text, text_input};
use rune_kit::Button;

use crate::jobs::Job;
use crate::ui::{self, FONT_MD, FONT_UI};
use crate::State;

const TITLEBAR_H: f32 = 28.0;
const TOOLBAR_H: f32 = 50.0;

fn titlebar_h() -> f32 {
    if cfg!(any(target_os = "macos", target_os = "windows")) { TITLEBAR_H } else { 0.0 }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = crate::theme::kit();
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());
    let compact = cx.touch_controls();

    let status = if s.jobs.is_pending() { "Working…".to_string() } else { s.status.clone() };

    let title_strip = el().key("titlebar").w_full().h(titlebar_h()).fill(k.c.bg_deep);

    let search = text_input(&s.query, FONT_UI)
        .key("search")
        .single_line()
        .w(if compact { 140.0 } else { 220.0 })
        .h(32.0)
        .on_edit(|s: &mut State| &mut s.query);

    let toolbar = row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(text(crate::TITLE).font(FONT_MD).color(k.c.text_base))
        .child(search)
        .child(spacer())
        .child(
            Button::new("Refresh")
                .on_press(|s: &mut State| {
                    let token_field = s.token.text.clone();
                    let job = if s.nav == 1 {
                        Job::RefreshWatch { items: s.watch.clone(), token_field }
                    } else {
                        Job::Discover {
                            preset: s.preset,
                            query: s.query.text.clone(),
                            token_field,
                            sort: s.sort,
                        }
                    };
                    s.status = "Fetching…".into();
                    s.jobs.request(job, crate::jobs::run);
                })
                .build(&k)
                .key("refresh"),
        );

    let hairline = el().w_full().h(1.0).fill(k.c.border_muted);

    let sidebar = col()
        .key("sidebar")
        .w(220.0)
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

    let screen = match s.nav {
        1 => ui::watchlist(s, &k),
        2 => ui::settings(s, &k),
        _ => ui::discover(s, &k),
    };

    let content = if compact && s.show_detail && s.nav != 2 {
        ui::detail(s, &k, true).key("content")
    } else if compact || s.nav == 2 {
        col().key("content").w_full().h_full().padding(16.0).fill(k.c.layer_01).child(screen)
    } else {
        row()
            .key("content")
            .w_full()
            .h_full()
            .child(col().w_full().h_full().grow(1.0).min_h(0.0).padding(16.0).fill(k.c.layer_01).child(screen))
            .child(el().w(1.0).h_full().fill(k.c.border_muted))
            .child(ui::detail(s, &k, false))
    };

    let body = if compact {
        col()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(compact_nav)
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

    let status_bar = el()
        .key("status")
        .w_full()
        .h(28.0)
        .px(12.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(text(status).font(FONT_UI).color(k.c.text_muted).truncate());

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
