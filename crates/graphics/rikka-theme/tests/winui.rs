use rikka_theme::Variant;
use rikka_theme::winui::{self, AccentPalette, SystemColors};
use rikka_types::Color;

#[test]
fn default_accent_maps_to_published_winui_roles() {
    for (variant, background, text, accent, on_accent, danger) in [
        (
            Variant::Light,
            "#f3f3f3",
            "#1a1a1a",
            "#0067c0",
            "#ffffff",
            "#c42b1c",
        ),
        (
            Variant::Dark,
            "#202020",
            "#ffffff",
            "#4cc2ff",
            "#000000",
            "#ff99a4",
        ),
    ] {
        let theme = winui::theme(variant, &AccentPalette::WINDOWS_DEFAULT);
        let palette = theme.palette();
        assert_eq!(theme.is_dark(), variant == Variant::Dark);
        assert_eq!(palette.background.to_hex(), background, "{variant:?}");
        assert_eq!(palette.text.to_hex(), text, "{variant:?}");
        assert_eq!(palette.accent.to_hex(), accent, "{variant:?}");
        assert_eq!(palette.on_accent.to_hex(), on_accent, "{variant:?}");
        assert_eq!(palette.danger.to_hex(), danger, "{variant:?}");
    }
}

#[test]
fn high_contrast_wears_system_colors() {
    let black = SystemColors {
        window: Color::hex(0x000000),
        window_text: Color::hex(0xffffff),
        highlight: Color::hex(0x1aebff),
        highlight_text: Color::hex(0x000000),
        hotlight: Color::hex(0x75e9fc),
        gray_text: Color::hex(0xa6a6a6),
        button_face: Color::hex(0x000000),
        button_text: Color::hex(0xffffff),
    };
    let white = SystemColors {
        window: Color::hex(0xffffff),
        window_text: Color::hex(0x000000),
        highlight: Color::hex(0x37006e),
        highlight_text: Color::hex(0xffffff),
        hotlight: Color::hex(0x00009f),
        gray_text: Color::hex(0x600000),
        button_face: Color::hex(0xffffff),
        button_text: Color::hex(0x000000),
    };
    for (colors, dark) in [(black, true), (white, false)] {
        let theme = winui::high_contrast(&colors);
        let palette = theme.palette();
        assert_eq!(theme.is_dark(), dark);
        assert!(!theme.translucency().is_translucent());
        assert_eq!(palette.background, colors.window);
        assert_eq!(palette.text, colors.window_text);
        assert_eq!(palette.accent, colors.highlight);
        assert_eq!(palette.on_accent, colors.highlight_text);
        assert_eq!(palette.selection, colors.highlight);
        assert_eq!(palette.on_selection, colors.highlight_text);
        assert_eq!(palette.surface_variant, colors.button_face);
        assert_eq!(palette.outline, colors.button_text);
    }
}
