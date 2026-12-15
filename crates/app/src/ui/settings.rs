use rune::{El, col, el, row, text, text_input};
use rune_kit::{Button, Kit};

use crate::State;
use crate::jobs::Job;

use super::{FONT_MD, FONT_SMALL, FONT_UI, RADIUS};

pub fn settings(s: &State, k: &Kit) -> El {
    let hint = if s.token_saved {
        "A GitHub token is saved on this device. Paste a new one to replace it, or clear it."
    } else {
        "Optional. Anonymous search is 10 requests per minute. A token raises that to 30. After a GitHub fetch, the status bar shows how many requests remain."
    };
    let mut card = col()
        .key("settings")
        .w_full()
        .max_w(560.0)
        .gap(10.0)
        .padding(16.0)
        .radius(RADIUS)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(text("GitHub token").font(FONT_MD).color(k.c.text_base))
        .child(text(hint).font(FONT_SMALL).color(k.c.text_muted))
        .child(
            text_input(&s.token, FONT_UI)
                .key("token")
                .single_line()
                .secure()
                .w_full()
                .h(40.0)
                .px(10.0)
                .radius(RADIUS)
                .border(1.0, k.c.border_muted)
                .on_edit(|s: &mut State| &mut s.token),
        );
    if s.token_saved {
        card = card.child(
            row()
                .gap(6.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(k.c.bg_accent))
                .child(
                    text("Token saved on this device")
                        .font(FONT_SMALL)
                        .color(k.c.text_muted),
                ),
        );
    }
    let mut actions = row().key("token-actions").gap(8.0).child(
        Button::new("Save token")
            .on_press(|s: &mut State| {
                let token = s.token.text.clone();
                s.jobs.request(Job::SaveToken { token }, crate::jobs::run);
            })
            .build(k)
            .key("save-token"),
    );
    if s.token_saved {
        actions = actions.child(
            Button::new("Clear token")
                .on_press(|s: &mut State| {
                    s.jobs.request(Job::ClearToken, crate::jobs::run);
                })
                .build(k)
                .key("clear-token"),
        );
    }
    card.child(actions)
}
