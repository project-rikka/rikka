use rikka_material_color::{Hct, Rgb, TonalPalette};
use rikka_theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Scheme {
    pub(crate) variant: Variant,
    pub(crate) ground: Rgb,
    pub(crate) glows: [Rgb; 3],
    pub(crate) cloth: Rgb,
    pub(crate) sheen: Rgb,
    pub(crate) shade: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Variant {
    Light,
    Dark,
}

pub(crate) struct Recipe {
    ground: Swatch,
    glows: [Swatch; 3],
    cloth: Swatch,
    sheen: Swatch,
    shade: Swatch,
    muddy: Option<HueBand>,
    pub(crate) vignette: f32,
    pub(crate) glow_strengths: [f32; 3],
    pub(crate) fold_depth: f32,
    pub(crate) sheen_intensity: f32,
    pub(crate) valley_depth: f32,
    pub(crate) grain: f32,
}

struct Swatch {
    turn: f64,
    chroma: f64,
    most_chroma: f64,
    tone: f64,
}

struct HueBand {
    from: f64,
    to: f64,
}

const NEIGHBOUR_BEFORE: f64 = -32.0;
const NEIGHBOUR_AFTER: f64 = 48.0;

const BROWN_WHEN_DARK: HueBand = HueBand {
    from: 40.0,
    to: 125.0,
};

const DARK: Recipe = Recipe {
    ground: Swatch {
        turn: 0.0,
        chroma: 0.3,
        most_chroma: 12.0,
        tone: 7.0,
    },
    glows: [
        Swatch {
            turn: 0.0,
            chroma: 1.3,
            most_chroma: 64.0,
            tone: 40.0,
        },
        Swatch {
            turn: NEIGHBOUR_BEFORE,
            chroma: 1.2,
            most_chroma: 58.0,
            tone: 30.0,
        },
        Swatch {
            turn: NEIGHBOUR_AFTER,
            chroma: 1.1,
            most_chroma: 54.0,
            tone: 26.0,
        },
    ],
    cloth: Swatch {
        turn: 8.0,
        chroma: 0.9,
        most_chroma: 48.0,
        tone: 46.0,
    },
    sheen: Swatch {
        turn: 0.0,
        chroma: 0.3,
        most_chroma: 16.0,
        tone: 93.0,
    },
    shade: Swatch {
        turn: 0.0,
        chroma: 0.4,
        most_chroma: 16.0,
        tone: 2.0,
    },
    muddy: Some(BROWN_WHEN_DARK),
    vignette: 0.28,
    glow_strengths: [0.95, 0.85, 0.8],
    fold_depth: 0.24,
    sheen_intensity: 0.5,
    valley_depth: 0.45,
    grain: 0.014,
};

const LIGHT: Recipe = Recipe {
    ground: Swatch {
        turn: 0.0,
        chroma: 0.15,
        most_chroma: 6.0,
        tone: 97.0,
    },
    glows: [
        Swatch {
            turn: 0.0,
            chroma: 1.1,
            most_chroma: 40.0,
            tone: 84.0,
        },
        Swatch {
            turn: NEIGHBOUR_BEFORE,
            chroma: 1.0,
            most_chroma: 36.0,
            tone: 88.0,
        },
        Swatch {
            turn: NEIGHBOUR_AFTER,
            chroma: 0.9,
            most_chroma: 34.0,
            tone: 90.0,
        },
    ],
    cloth: Swatch {
        turn: 8.0,
        chroma: 0.4,
        most_chroma: 22.0,
        tone: 96.0,
    },
    sheen: Swatch {
        turn: 0.0,
        chroma: 0.0,
        most_chroma: 0.0,
        tone: 100.0,
    },
    shade: Swatch {
        turn: 0.0,
        chroma: 0.6,
        most_chroma: 28.0,
        tone: 62.0,
    },
    muddy: None,
    vignette: 0.05,
    glow_strengths: [0.9, 0.85, 0.8],
    fold_depth: 0.22,
    sheen_intensity: 0.75,
    valley_depth: 0.3,
    grain: 0.01,
};

impl Scheme {
    pub(crate) fn of(theme: &Theme) -> Scheme {
        let [red, green, blue, _] = theme.opaque_palette().accent.to_rgba8();
        let accent = Hct::of(Rgb::new(red, green, blue));
        let variant = match theme.is_dark() {
            true => Variant::Dark,
            false => Variant::Light,
        };
        let recipe = variant.recipe();
        let swatch = |swatch: &Swatch| swatch.of(accent, recipe.muddy.as_ref());
        Scheme {
            variant,
            ground: swatch(&recipe.ground),
            glows: recipe.glows.each_ref().map(swatch),
            cloth: swatch(&recipe.cloth),
            sheen: swatch(&recipe.sheen),
            shade: swatch(&recipe.shade),
        }
    }
}

impl Variant {
    pub(crate) fn recipe(self) -> &'static Recipe {
        match self {
            Variant::Light => &LIGHT,
            Variant::Dark => &DARK,
        }
    }
}

impl Swatch {
    fn of(&self, accent: Hct, muddy: Option<&HueBand>) -> Rgb {
        let turned = |turn: f64| (accent.hue() + turn).rem_euclid(360.0);
        let hue = match muddy {
            Some(band) if band.holds(turned(self.turn)) => band.away(turned(-self.turn)),
            _ => turned(self.turn),
        };
        let chroma = (accent.chroma() * self.chroma).min(self.most_chroma);
        TonalPalette::new(hue, chroma).tone(self.tone)
    }
}

impl HueBand {
    fn holds(&self, hue: f64) -> bool {
        (self.from..self.to).contains(&hue)
    }

    fn away(&self, hue: f64) -> f64 {
        match self.holds(hue) {
            false => hue,
            true if hue - self.from < self.to - hue => self.from,
            true => self.to,
        }
    }
}
