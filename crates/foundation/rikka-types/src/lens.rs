use crate::size::Size;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensBevel {
    pub width: f32,
    pub depth: f32,
    pub displacement: f32,
}

impl LensBevel {
    pub const NONE: LensBevel = LensBevel {
        width: 0.0,
        depth: 0.0,
        displacement: 0.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Lens {
    bevel: f32,
    depth: f32,
    frost: f32,
    ior: f32,
    dispersion: f32,
    adapt: f32,
    vibrancy: f32,
    highlight: f32,
    rim: f32,
}

impl Lens {
    pub const CROWN_GLASS_IOR: f32 = 1.52;

    const DEFAULT_BEVEL: f32 = 28.0;

    const DEFAULT_DEPTH: f32 = 32.0;

    const DEFAULT_FROST: f32 = 0.4;

    const DEFAULT_DISPERSION: f32 = 0.04;

    const DEFAULT_ADAPT: f32 = 0.35;

    const DEFAULT_VIBRANCY: f32 = 1.5;

    const DEFAULT_HIGHLIGHT: f32 = 0.6;

    const DEFAULT_RIM: f32 = 1.0;
}

impl Lens {
    pub fn new() -> Lens {
        Lens {
            bevel: Lens::DEFAULT_BEVEL,
            depth: Lens::DEFAULT_DEPTH,
            frost: Lens::DEFAULT_FROST,
            ior: Lens::CROWN_GLASS_IOR,
            dispersion: Lens::DEFAULT_DISPERSION,
            adapt: Lens::DEFAULT_ADAPT,
            vibrancy: Lens::DEFAULT_VIBRANCY,
            highlight: Lens::DEFAULT_HIGHLIGHT,
            rim: Lens::DEFAULT_RIM,
        }
    }

    pub fn flat() -> Lens {
        Lens {
            bevel: 0.0,
            depth: 0.0,
            frost: 1.0,
            ior: 1.0,
            dispersion: 0.0,
            adapt: 0.0,
            vibrancy: 1.0,
            highlight: Lens::DEFAULT_HIGHLIGHT,
            rim: Lens::DEFAULT_RIM,
        }
    }

    pub fn with_bevel(mut self, pixels: f32) -> Lens {
        self.bevel = pixels.max(0.0);
        self
    }

    pub fn with_depth(mut self, pixels: f32) -> Lens {
        self.depth = pixels.max(0.0);
        self
    }

    pub fn with_frost(mut self, frost: f32) -> Lens {
        self.frost = clamp_unit(frost);
        self
    }

    pub fn with_ior(mut self, ior: f32) -> Lens {
        self.ior = ior.max(1.0);
        self
    }

    pub fn with_dispersion(mut self, dispersion: f32) -> Lens {
        self.dispersion = clamp_unit(dispersion);
        self
    }

    pub fn with_adapt(mut self, adapt: f32) -> Lens {
        self.adapt = clamp_unit(adapt);
        self
    }

    pub fn with_vibrancy(mut self, saturation: f32) -> Lens {
        self.vibrancy = saturation.max(0.0);
        self
    }

    pub fn with_highlight(mut self, highlight: f32) -> Lens {
        self.highlight = clamp_unit(highlight);
        self
    }

    pub fn with_rim(mut self, pixels: f32) -> Lens {
        self.rim = pixels.max(0.0);
        self
    }

    pub fn scaled(mut self, factor: f32) -> Lens {
        let factor = factor.max(0.0);
        self.bevel *= factor;
        self.depth *= factor;
        self.rim *= factor;
        self
    }

    #[must_use]
    pub fn refracts(self) -> bool {
        self.ior > 1.0 && self.bevel > 0.0 && self.depth > 0.0
    }

    #[must_use]
    pub fn bevel(self) -> f32 {
        self.bevel
    }

    #[must_use]
    pub fn depth(self) -> f32 {
        self.depth
    }

    #[must_use]
    pub fn frost(self) -> f32 {
        self.frost
    }

    #[must_use]
    pub fn ior(self) -> f32 {
        self.ior
    }

    #[must_use]
    pub fn dispersion(self) -> f32 {
        self.dispersion
    }

    #[must_use]
    pub fn adapt(self) -> f32 {
        self.adapt
    }

    #[must_use]
    pub fn vibrancy(self) -> f32 {
        self.vibrancy
    }

    #[must_use]
    pub fn highlight(self) -> f32 {
        self.highlight
    }

    #[must_use]
    pub fn rim(self) -> f32 {
        self.rim
    }

    #[must_use]
    pub fn edge(self) -> f32 {
        self.bevel.max(self.rim)
    }

    #[must_use]
    pub fn bevel_for(self, size: Size) -> LensBevel {
        if !self.refracts() {
            return LensBevel::NONE;
        }
        let half = (size.min_side() * 0.5).max(0.0);
        let width = self.bevel.min(half);
        let depth = self.depth * width / self.bevel;
        let displacement = depth * self.steepest_bend() * (1.0 + self.dispersion);
        let held = match displacement > half {
            true => half / displacement,
            false => 1.0,
        };
        LensBevel {
            width,
            depth: depth * held,
            displacement: displacement * held,
        }
    }

    fn steepest_bend(self) -> f32 {
        (self.ior * self.ior - 1.0).max(0.0).sqrt()
    }
}

impl Default for Lens {
    fn default() -> Lens {
        Lens::new()
    }
}

#[expect(
    clippy::manual_clamp,
    reason = "clamp passes a NaN through and this must not"
)]
fn clamp_unit(value: f32) -> f32 {
    value.max(0.0).min(1.0)
}
