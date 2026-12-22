use rikka_settings::Store;
use rikka_settings::session::appearance;
use rikka_theme::{Accent, MaterialStyle, MaterialYou, Shadows, Translucency};
use rikka_types::{Color, Point};

use crate::session::dress;

pub(crate) fn material(store: &Store) -> MaterialYou {
    let text = |key: &str| store.get::<String>(key).unwrap_or_default();
    let contrast = store
        .get::<f64>(appearance::MATERIAL_CONTRAST)
        .unwrap_or(appearance::MATERIAL_CONTRAST_DEFAULT);
    let generated = match source(&text(appearance::MATERIAL_SOURCE)) {
        Some(source) => MaterialYou::new(source),
        None => MaterialYou::default(),
    };
    generated
        .style(style(&text(appearance::MATERIAL_STYLE)))
        .contrast(contrast as f32)
}

pub(crate) fn accent(store: &Store) -> Accent {
    let setting = store.get::<String>(appearance::ACCENT).unwrap_or_default();
    Accent::parse(&setting).unwrap_or_else(|| {
        tracing::warn!("`{setting}` is not an accent, wearing the theme's own");
        Accent::Theme
    })
}

pub(crate) fn glaze(store: &Store) -> Translucency {
    let number = |key: &str, fallback: f64| store.get::<f64>(key).unwrap_or(fallback);
    let blurs = store
        .get::<bool>(appearance::BLUR)
        .unwrap_or(appearance::BLUR_DEFAULT);
    dress::glaze(
        number(appearance::OPACITY, appearance::OPACITY_DEFAULT),
        blurs,
        number(appearance::BLUR_RADIUS, appearance::BLUR_RADIUS_DEFAULT),
    )
}

pub(crate) fn shadows(store: &Store) -> Option<Shadows> {
    let casts = store
        .get::<bool>(appearance::SHADOWS)
        .unwrap_or(appearance::SHADOWS_DEFAULT);
    if !casts {
        return None;
    }
    let number = |key: &str, fallback: f64| store.get::<f64>(key).unwrap_or(fallback) as f32;
    let offset = Point::new(
        number(
            appearance::SHADOW_OFFSET_X,
            appearance::SHADOW_OFFSET_X_DEFAULT,
        ),
        number(
            appearance::SHADOW_OFFSET_Y,
            appearance::SHADOW_OFFSET_Y_DEFAULT,
        ),
    );
    Some(
        Shadows::new(
            number(
                appearance::SHADOW_SOFTNESS,
                appearance::SHADOW_SOFTNESS_DEFAULT,
            ),
            shadow_color(store),
        )
        .with_spread(number(
            appearance::SHADOW_SPREAD,
            appearance::SHADOW_SPREAD_DEFAULT,
        ))
        .with_offset(offset)
        .with_opacity(
            number(
                appearance::SHADOW_OPACITY,
                appearance::SHADOW_OPACITY_DEFAULT,
            ),
            number(
                appearance::SHADOW_UNFOCUSED_OPACITY,
                appearance::SHADOW_UNFOCUSED_OPACITY_DEFAULT,
            ),
        ),
    )
}

fn shadow_color(store: &Store) -> Color {
    let setting = store
        .get::<String>(appearance::SHADOW_COLOR)
        .unwrap_or_default();
    Color::parse_hex(&setting).unwrap_or_else(|| {
        tracing::warn!("`{setting}` is not a shadow colour, casting black");
        Color::BLACK
    })
}

fn source(setting: &str) -> Option<Color> {
    if setting == appearance::UNSET {
        return None;
    }
    let parsed = Color::parse_hex(setting);
    if parsed.is_none() {
        tracing::warn!("`{setting}` is not a color, using built-in seed color");
    }
    parsed
}

fn style(setting: &str) -> MaterialStyle {
    MaterialStyle::from_slug(setting).unwrap_or_else(|| {
        if !setting.is_empty() && setting != appearance::MATERIAL_STYLE_DEFAULT {
            tracing::warn!("unknown Material You scheme `{setting}`, using default");
        }
        MaterialStyle::default()
    })
}
