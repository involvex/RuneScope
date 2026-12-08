//! Root Access palette: AMOLED black + phosphor green (see involvex/root-access-windows-theme).

use rune::Color;
use rune_kit::Kit;

// Keep the workspace pin live without shipping OpenCode chrome.
const _: fn(bool) -> &'static Kit = rune_theme_opencode::kit;

fn p3(r: u8, g: u8, b: u8) -> Color {
    Color::p3(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// Kit for every surface in the app. Always dark; matches Root Access DESIGN.md colors.
pub fn kit() -> Kit {
    let black = Color::BLACK;
    let phosphor = p3(0x00, 0xFF, 0x41);
    let highlight = p3(0x4A, 0xFF, 0x7A);
    let muted = p3(0x0A, 0x1F, 0x0F);
    let dim = phosphor.alpha(0.35);
    let soft = highlight.alpha(0.75);

    let mut k = Kit::neutral(true);
    k.c.page = black;
    k.c.bg_base = black;
    k.c.bg_deep = black;
    k.c.layer_01 = muted;
    k.c.layer_02 = muted.mix(phosphor.alpha(0.12), 0.35);
    k.c.layer_03 = muted;
    k.c.layer_04 = phosphor.alpha(0.2);
    k.c.bg_accent = phosphor;
    k.c.bg_button_neutral = muted;
    k.c.bg_icon_button_contrast = phosphor;
    k.c.bg_inverse = phosphor;
    k.c.bg_contrast = phosphor;
    k.c.text_base = phosphor;
    k.c.text_muted = soft;
    k.c.text_faint = highlight.alpha(0.45);
    k.c.text_inverse = black;
    k.c.text_contrast = black;
    k.c.text_accent = highlight;
    k.c.icon_base = phosphor;
    k.c.icon_muted = soft;
    k.c.icon_faint = dim;
    k.c.icon_inverse = black;
    k.c.icon_contrast = black;
    k.c.icon_accent = phosphor;
    k.c.border_muted = dim;
    k.c.border_base = phosphor.alpha(0.55);
    k.c.border_strong = phosphor;
    k.c.border_focus = phosphor;
    k.c.hover = phosphor.alpha(0.12);
    k.c.pressed = phosphor.alpha(0.22);
    k.c.surface_base = muted;
    k.c.surface_weak = black;
    k.c.surface_hover = phosphor.alpha(0.1);
    k.c.surface_raised = muted;
    k.c.surface_raised_base = muted;
    k.c.knob = phosphor;
    k.c.knob_on = black;
    k.c.submit_fg = black;
    k.c.submit_icon = black;
    k.radius.xs = 0.0;
    k.radius.sm = 2.0;
    k.radius.md = 2.0;
    k.radius.lg = 2.0;
    k.radius.xl = 2.0;
    k
}
