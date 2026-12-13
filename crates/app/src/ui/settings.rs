use rune::{El, col, text, text_input};
use rune_kit::{Button, Kit};

use crate::jobs::Job;
use crate::State;

use super::{FONT_MD, FONT_UI};

pub fn settings(s: &State, k: &Kit) -> El {
    let hint = if s.token_saved {
        "A GitHub token is saved on this device. Paste a new one to replace it, or clear it."
    } else {
        "Optional. Anonymous search is 10 requests per minute. A token raises that to 30. After a GitHub fetch, the status bar shows how many requests remain."
    };
    let mut pane = col()
        .key("settings")
        .w_full()
        .h_full()
        .gap(12.0)
        .child(text("Settings").font(FONT_MD).color(k.c.text_base))
        .child(text(hint).font(FONT_UI).color(k.c.text_muted))
        .child(
            text_input(&s.token, FONT_UI)
                .key("token")
                .single_line()
                .secure()
                .w_full()
                .h(36.0)
                .on_edit(|s: &mut State| &mut s.token),
        )
        .child(
            Button::new("Save token")
                .on_press(|s: &mut State| {
                    let token = s.token.text.clone();
                    s.jobs.request(Job::SaveToken { token }, crate::jobs::run);
                })
                .build(k)
                .key("save-token"),
        );
    if s.token_saved {
        pane = pane.child(
            Button::new("Clear token")
                .on_press(|s: &mut State| {
                    s.jobs.request(Job::ClearToken, crate::jobs::run);
                })
                .build(k)
                .key("clear-token"),
        );
    }
    pane
}
