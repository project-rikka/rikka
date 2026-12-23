use rikka_types::Color;

use crate::colors::Role;
use crate::spec::ThemeSpec;
use crate::theme::Theme;
use crate::tone;
use crate::translucency::Translucency;
use crate::variant::Variant;

const RIM_CHROMA: f64 = 24.0;

const LIQUID_RIM_SHARE: f32 = 0.7;

struct Pane {
    glass_opacity: f32,
    liquid_opacity: f32,
    frost_opacity: f32,
    rim_tone: f32,
    rim_alpha: f32,
}

const DARK: Pane = Pane {
    glass_opacity: 0.42,
    liquid_opacity: 0.30,
    frost_opacity: 0.24,
    rim_tone: 90.0,
    rim_alpha: 0.20,
};

const LIGHT: Pane = Pane {
    glass_opacity: 0.48,
    liquid_opacity: 0.36,
    frost_opacity: 0.28,
    rim_tone: 30.0,
    rim_alpha: 0.16,
};

const fn pane(variant: Variant) -> &'static Pane {
    match variant {
        Variant::Dark => &DARK,
        Variant::Light => &LIGHT,
    }
}

impl ThemeSpec {
    #[must_use]
    pub fn glass(mut self) -> ThemeSpec {
        let pane = pane(self.variant);
        self.opacity = self.opacity.min(pane.glass_opacity);
        self.frost = false;
        let border = rim(self.colors.accent(), pane);
        self.colors.set(Role::Border, border);
        self
    }

    #[must_use]
    pub fn liquid(self) -> ThemeSpec {
        let mut spec = self.glass();
        let pane = pane(spec.variant);
        spec.opacity = spec.opacity.min(pane.liquid_opacity);
        spec.lens.get_or_insert_default();
        let border = rim(spec.colors.accent(), pane).scale_alpha(LIQUID_RIM_SHARE);
        spec.colors.set(Role::Border, border);
        spec
    }

    #[must_use]
    pub fn frost(self) -> ThemeSpec {
        let mut spec = self.glass();
        spec.opacity = spec.opacity.min(pane(spec.variant).frost_opacity);
        spec.lens = None;
        spec.frost = true;
        spec
    }
}

impl Theme {
    pub fn glass(self) -> Theme {
        let pane = pane(self.variant());
        let translucency = self.translucency();
        let opacity = translucency.opacity().min(pane.glass_opacity);
        let outline = rim(self.opaque_palette().accent, pane);
        self.glazed(
            Translucency::new(opacity).with_lens(translucency.lens()),
            outline,
        )
    }

    pub fn liquid(self) -> Theme {
        let glass = self.glass();
        let translucency = glass.translucency();
        let opacity = translucency
            .opacity()
            .min(pane(glass.variant()).liquid_opacity);
        let lens = translucency.lens().unwrap_or_default();
        let outline = glass.opaque_palette().outline.scale_alpha(LIQUID_RIM_SHARE);
        glass.glazed(Translucency::new(opacity).with_lens(Some(lens)), outline)
    }
}

fn rim(accent: Color, pane: &Pane) -> Color {
    tone::muted(accent, pane.rim_tone, RIM_CHROMA).with_alpha(pane.rim_alpha)
}
