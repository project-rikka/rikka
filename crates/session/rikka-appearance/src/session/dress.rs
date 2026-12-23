use rikka_settings::session::appearance::Background;
use rikka_theme::{ThemeSpec, Translucency};

pub(crate) fn dressed(spec: ThemeSpec, background: Background) -> ThemeSpec {
    match background {
        Background::Solid => spec,
        Background::Glass => spec.glass(),
        Background::Liquid => spec.liquid(),
        Background::Frost => spec.frost(),
    }
}

pub(crate) fn glaze(opacity: f64, blurs: bool, radius: f64) -> Translucency {
    let glaze = Translucency::new(opacity as f32);
    match blurs {
        true => glaze.with_blur(radius as f32),
        false => glaze,
    }
}
