use rikka_types::{Color, Frost, Lens};

use crate::frost;
use crate::palette::Palette;

struct Shares {
    surface: f32,
    variant: f32,
    selection: f32,
    outline: f32,
}

const GLASS: Shares = Shares {
    surface: 0.88,
    variant: 0.80,
    selection: 0.55,
    outline: 0.50,
};

const FROSTED: Shares = Shares {
    surface: 0.96,
    variant: 0.92,
    selection: 0.70,
    outline: 0.25,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Material {
    Plain,
    Lens(Lens),
    Frost(Frost),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Translucency {
    opacity: f32,
    blur: Option<f32>,
    material: Material,
}

impl Translucency {
    pub const MAX_BLUR: f32 = 128.0;

    pub const SCRIM_BLUR: f32 = 32.0;

    pub const fn opaque() -> Translucency {
        Translucency {
            opacity: 1.0,
            blur: None,
            material: Material::Plain,
        }
    }

    pub fn new(opacity: f32) -> Translucency {
        Translucency {
            opacity: opacity.clamp(0.0, 1.0),
            ..Translucency::opaque()
        }
    }

    pub fn with_blur(mut self, radius: f32) -> Translucency {
        self.blur = Some(radius.clamp(0.0, Translucency::MAX_BLUR));
        self
    }

    pub fn with_lens(mut self, lens: Option<Lens>) -> Translucency {
        match lens {
            Some(lens) => self.material = Material::Lens(lens),
            None if matches!(self.material, Material::Lens(_)) => self.material = Material::Plain,
            None => {}
        }
        self
    }

    pub(crate) fn with_frost(mut self, frost: Option<Frost>) -> Translucency {
        match frost {
            Some(frost) => self.material = Material::Frost(frost),
            None if matches!(self.material, Material::Frost(_)) => self.material = Material::Plain,
            None => {}
        }
        self
    }

    pub fn combine(self, session: Translucency) -> Translucency {
        let opacity = match (self.material, session.blur) {
            (Material::Frost(_), None) => 1.0,
            _ => self.opacity * session.opacity,
        };
        Translucency {
            opacity,
            blur: session.blur,
            material: self.material,
        }
    }

    #[must_use]
    pub fn opacity(self) -> f32 {
        self.opacity
    }

    #[must_use]
    pub fn is_translucent(self) -> bool {
        self.opacity < 1.0
    }

    #[must_use]
    pub fn backdrop_radius(self) -> Option<f32> {
        match self.material {
            Material::Frost(_) => self.blur.map(|_| Frost::BLUR_RADIUS),
            Material::Plain | Material::Lens(_) => self.blur.filter(|radius| *radius > 0.0),
        }
    }

    #[must_use]
    pub fn blur_radius(self) -> Option<f32> {
        self.backdrop_radius().filter(|_| self.is_translucent())
    }

    #[must_use]
    pub fn lens(self) -> Option<Lens> {
        match self.material {
            Material::Lens(lens) => self.blur_radius().map(|_| lens),
            Material::Plain | Material::Frost(_) => None,
        }
    }

    #[must_use]
    pub fn pane_lens(self) -> Option<Lens> {
        match self.material {
            Material::Lens(lens) => Some(lens),
            Material::Frost(_) => Some(frost::sheen()),
            Material::Plain => None,
        }
    }

    #[must_use]
    pub fn frost(self) -> Option<Frost> {
        match self.material {
            Material::Frost(frost) => Some(frost),
            Material::Plain | Material::Lens(_) => None,
        }
    }

    pub(crate) fn derive(self, palette: Palette) -> Palette {
        if !self.is_translucent() {
            return palette;
        }
        let shares = self.shares();
        Palette {
            background: self.fade(palette.background, 1.0),
            surface: self.fade(palette.surface, shares.surface),
            surface_variant: self.fade(palette.surface_variant, shares.variant),
            selection: self.fade(palette.selection, shares.selection),
            outline: self.fade(palette.outline, shares.outline),
            ..palette
        }
    }

    fn shares(self) -> &'static Shares {
        match self.material {
            Material::Frost(_) => &FROSTED,
            Material::Plain | Material::Lens(_) => &GLASS,
        }
    }

    fn fade(self, color: Color, share: f32) -> Color {
        color.scale_alpha(1.0 - (1.0 - self.opacity) * share)
    }
}
