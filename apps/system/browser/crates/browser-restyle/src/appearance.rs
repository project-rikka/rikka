use rikka_theme::Theme;
use rikka_types::Color;
use rikka_web::{SystemAppearance, SystemColors};

const LINK_CONTRAST: f32 = 4.5;
const LEGIBILITY_STEPS: u8 = 20;

fn legible(color: Color, ground: Color, ink: Color) -> Color {
    (0..=LEGIBILITY_STEPS)
        .map(|step| color.mix(ink, f32::from(step) / f32::from(LEGIBILITY_STEPS)))
        .find(|candidate| candidate.contrast_ratio(ground) >= LINK_CONTRAST)
        .unwrap_or(ink)
}

pub fn system_appearance(theme: &Theme, themed: bool) -> SystemAppearance {
    SystemAppearance {
        dark: theme.is_dark(),
        colors: themed.then(|| system_colors(theme)),
    }
}

fn system_colors(theme: &Theme) -> SystemColors {
    let palette = theme.opaque_palette();
    SystemColors {
        canvas: palette.background,
        canvas_text: palette.text,
        field: palette.surface,
        field_text: palette.text,
        button: palette.surface_variant,
        button_text: palette.text,
        button_border: palette.outline,
        button_hover: theme.hovered(palette.surface_variant),
        button_active: theme.pressed(palette.surface_variant),
        gray_text: palette.text_muted,
        accent: palette.accent,
        accent_text: palette.on_accent,
        highlight: palette.selection,
        highlight_text: palette.on_selection,
        link: legible(palette.accent, palette.background, palette.text),
        visited_link: legible(theme.ansi().magenta(), palette.background, palette.text),
        mark: palette.warning,
        mark_text: palette.on_warning,
        scrollbar: palette.background,
        scrollbar_thumb: palette.outline,
        scrollbar_thumb_hover: palette.text_muted,
    }
}
