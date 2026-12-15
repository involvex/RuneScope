//! Root Access palette: AMOLED black + phosphor green (see involvex/root-access-windows-theme).
//!
//! Phosphor is the accent (selection, focus, watched state); body text is a pale phosphor-tinted
//! white so long lists stop glaring. Surfaces step up in lightness instead of tinting with alpha.

use rune::Color;
use rune_kit::{Kit, StateColors};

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

    // Surface ladder: content -> raised -> hover/selected -> floating.
    let layer_01 = p3(0x0B, 0x10, 0x0C);
    let layer_02 = p3(0x12, 0x1A, 0x13);
    let layer_03 = p3(0x18, 0x21, 0x18);

    // Text ladder: pale tinted white for body copy, greys for meta, phosphor reserved for accent.
    let text_base = p3(0xD8, 0xF5, 0xDC);
    let text_muted = p3(0x93, 0xA3, 0x93);
    let text_faint = p3(0x5F, 0x6F, 0x61);

    let border_muted = p3(0x24, 0x30, 0x28);
    let border_base = p3(0x33, 0x47, 0x3A);
    let surface_disabled = p3(0x16, 0x1C, 0x17);

    let state = |bg: Color, fg: Color, border: Color| StateColors {
        bg,
        fg,
        border,
        icon: fg,
    };

    let mut k = Kit::neutral(true);
    k.c.page = black;
    k.c.bg_base = black;
    k.c.bg_deep = black;
    k.c.layer_01 = layer_01;
    k.c.layer_02 = layer_02;
    k.c.layer_03 = layer_03;
    k.c.layer_04 = phosphor.alpha(0.18);
    k.c.bg_accent = phosphor;
    k.c.bg_button_neutral = layer_02;
    k.c.bg_icon_button_contrast = phosphor;
    k.c.bg_inverse = phosphor;
    k.c.bg_contrast = phosphor;
    k.c.submit_highlight = Color::WHITE.alpha(0.2);
    k.c.submit_hover = Color::WHITE.alpha(0.12);
    k.c.text_base = text_base;
    k.c.text_muted = text_muted;
    k.c.text_faint = text_faint;
    k.c.text_inverse = black;
    k.c.text_contrast = black;
    k.c.text_accent = phosphor;
    k.c.icon_base = text_base;
    k.c.icon_muted = text_muted;
    k.c.icon_faint = text_faint;
    k.c.icon_inverse = black;
    k.c.icon_contrast = black;
    k.c.icon_accent = phosphor;
    k.c.border_muted = border_muted;
    k.c.border_base = border_base;
    k.c.border_strong = phosphor;
    k.c.border_focus = phosphor;
    k.c.hover = phosphor.alpha(0.08);
    k.c.pressed = phosphor.alpha(0.16);
    k.c.contrast_hover = Color::WHITE.alpha(0.1);
    k.c.contrast_pressed = Color::WHITE.alpha(0.2);
    k.c.scrim = black.alpha(0.6);
    k.c.depth_top = Color::WHITE;
    k.c.depth_bottom = Color::WHITE.alpha(0.0);
    k.c.white = Color::WHITE;
    k.c.black = black;
    k.c.success = state(p3(0x0C, 0x2B, 0x16), highlight, phosphor);
    k.c.warning = state(
        p3(0x2B, 0x21, 0x0C),
        p3(0xFF, 0xC7, 0x5C),
        p3(0x8A, 0x6D, 0x1F),
    );
    k.c.danger = state(
        p3(0x2B, 0x0C, 0x0E),
        p3(0xFF, 0x7A, 0x84),
        p3(0x8A, 0x2A, 0x30),
    );
    k.c.info = state(p3(0x0C, 0x24, 0x16), highlight, p3(0x2A, 0x5C, 0x3A));
    k.c.surface_base = layer_02;
    k.c.surface_weak = layer_01;
    k.c.surface_hover = layer_02;
    k.c.surface_raised = layer_01;
    k.c.surface_raised_base = layer_01;
    k.c.surface_raised_hover = layer_02;
    k.c.surface_float = layer_03;
    k.c.surface_disabled = surface_disabled;
    k.c.border_weak = border_muted;
    k.c.border_hover = border_base;
    k.c.border_active = phosphor;
    k.c.border_disabled = border_muted;
    k.c.text_strong = text_base;
    k.c.text_weak = text_muted;
    k.c.text_invert_strong = black;
    k.c.icon_weaker = text_faint;
    k.c.std_border = border_base;
    k.c.std_icon = text_muted;
    k.c.std_icon_invert = black;
    k.c.std_icon_strong = text_base;
    k.c.std_text = text_base;
    k.c.knob = phosphor;
    k.c.knob_on = black;
    k.c.submit_fg = black;
    k.c.submit_icon = black;
    k.radius.xs = 2.0;
    k.radius.sm = 4.0;
    k.radius.md = 6.0;
    k.radius.lg = 8.0;
    k.radius.xl = 10.0;
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchy_stays_layered_and_readable() {
        let k = kit();
        // Body text is a pale tint, not the saturated accent.
        assert_ne!(k.c.text_base, k.c.bg_accent);
        assert!(k.c.text_base.luminance() > k.c.text_muted.luminance());
        assert!(k.c.text_muted.luminance() > k.c.text_faint.luminance());
        // Surfaces step up instead of collapsing to one colour.
        assert!(k.c.layer_02.luminance() > k.c.layer_01.luminance());
        assert!(k.c.layer_03.luminance() > k.c.layer_02.luminance());
        assert_eq!(k.c.page, Color::BLACK);
        assert_eq!(k.c.bg_accent, p3(0x00, 0xFF, 0x41));
    }
}
