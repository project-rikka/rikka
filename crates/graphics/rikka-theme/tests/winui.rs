use rikka_theme::Variant;
use rikka_theme::winui::{self, AccentPalette, SystemColors};
use rikka_types::Color;

struct Expected {
    background: &'static str,
    surface: &'static str,
    surface_variant: &'static str,
    text: &'static str,
    accent: &'static str,
    on_accent: &'static str,
    danger: &'static str,
}

#[test]
fn default_accent_maps_to_published_winui_roles() {
    for (variant, expected) in [
        (
            Variant::Light,
            Expected {
                background: "#f3f3f3",
                surface: "#fbfbfb",
                surface_variant: "#eaeaea",
                text: "#1a1a1a",
                accent: "#0067c0",
                on_accent: "#ffffff",
                danger: "#c42b1c",
            },
        ),
        (
            Variant::Dark,
            Expected {
                background: "#202020",
                surface: "#2b2b2b",
                surface_variant: "#2d2d2d",
                text: "#ffffff",
                accent: "#4cc2ff",
                on_accent: "#000000",
                danger: "#ff99a4",
            },
        ),
    ] {
        let theme = winui::theme(variant, &AccentPalette::WINDOWS_DEFAULT);
        let palette = theme.palette();
        assert_eq!(theme.is_dark(), variant == Variant::Dark);
        for (role, actual, expected) in [
            ("background", palette.background, expected.background),
            ("surface", palette.surface, expected.surface),
            (
                "surface_variant",
                palette.surface_variant,
                expected.surface_variant,
            ),
            ("text", palette.text, expected.text),
            ("accent", palette.accent, expected.accent),
            ("on_accent", palette.on_accent, expected.on_accent),
            ("danger", palette.danger, expected.danger),
        ] {
            assert_eq!(actual.to_hex(), expected, "{variant:?} {role}");
        }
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
