use rikka_settings::session::appearance::Background;
use rikka_theme::{MicaKind, ThemeSpec, Translucency};

pub(crate) fn dressed(spec: ThemeSpec, background: Background) -> ThemeSpec {
    match background {
        Background::Solid => spec,
        Background::Glass => spec.glass(),
        Background::Liquid => spec.liquid(),
        Background::Mica => spec.mica(MicaKind::Base),
        Background::MicaAlt => spec.mica(MicaKind::Alt),
    }
}

pub(crate) fn glaze(opacity: f64, blurs: bool, radius: f64) -> Translucency {
    let glaze = Translucency::new(opacity as f32);
    match blurs {
        true => glaze.with_blur(radius as f32),
        false => glaze,
    }
}
