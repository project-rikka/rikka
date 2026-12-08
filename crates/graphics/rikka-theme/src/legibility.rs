use rikka_material_color::Hct;
use rikka_types::Color;
use rikka_types::srgb::contrast_ratio;

use crate::tone;

const LIGHT_INK_TONE: f32 = 90.0;
const DARK_INK_TONE: f32 = 30.0;
const BRIGHTEST_TONE: f32 = 100.0;
const DARKEST_TONE: f32 = 0.0;
const TONE_PRECISION: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    darkest: f32,
    brightest: f32,
}

impl Ground {
    #[must_use]
    pub fn new(darkest: f32, brightest: f32) -> Ground {
        let (first, second) = (darkest.clamp(0.0, 1.0), brightest.clamp(0.0, 1.0));
        Ground {
            darkest: first.min(second),
            brightest: first.max(second),
        }
    }

    #[must_use]
    pub fn of(color: Color) -> Ground {
        let luminance = color.relative_luminance();
        Ground::new(luminance, luminance)
    }

    #[must_use]
    pub fn darkest(self) -> f32 {
        self.darkest
    }

    #[must_use]
    pub fn brightest(self) -> f32 {
        self.brightest
    }

    #[must_use]
    pub fn polarity(self) -> Polarity {
        match contrast_ratio(1.0, self.brightest) >= contrast_ratio(0.0, self.darkest) {
            true => Polarity::Light,
            false => Polarity::Dark,
        }
    }

    #[must_use]
    pub fn veiled(self, veil: Color) -> Ground {
        let (under, cover) = (veil.relative_luminance(), veil.a.clamp(0.0, 1.0));
        let through = |luminance: f32| luminance + (under - luminance) * cover;
        Ground::new(through(self.darkest), through(self.brightest))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    Light,
    Dark,
}

impl Polarity {
    #[must_use]
    pub fn ink(self, hue: Color, ground: Ground, contrast: Contrast) -> Color {
        let (preferred, extreme, nearest) = match self {
            Polarity::Light => (LIGHT_INK_TONE, BRIGHTEST_TONE, ground.brightest),
            Polarity::Dark => (DARK_INK_TONE, DARKEST_TONE, ground.darkest),
        };
        let hct = Hct::of(tone::rgb(hue));
        let tinted =
            |tone: f32| tone::from_rgb(Hct::solve(hct.hue(), hct.chroma(), f64::from(tone)).rgb());
        let meets = |tone: f32| {
            contrast_ratio(tinted(tone).relative_luminance(), nearest) >= contrast.ratio()
        };
        if meets(preferred) {
            return tinted(preferred);
        }
        if !meets(extreme) {
            return tinted(extreme);
        }
        let (mut short, mut enough) = (preferred, extreme);
        while (enough - short).abs() > TONE_PRECISION {
            let middle = (short + enough) / 2.0;
            match meets(middle) {
                true => enough = middle,
                false => short = middle,
            }
        }
        tinted(enough)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contrast {
    Large,
    Body,
}

impl Contrast {
    #[must_use]
    pub const fn ratio(self) -> f32 {
        match self {
            Contrast::Large => 3.0,
            Contrast::Body => 4.5,
        }
    }
}
