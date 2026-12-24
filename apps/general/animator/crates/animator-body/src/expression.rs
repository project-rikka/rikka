use std::collections::BTreeMap;

use rikka_vrm::ExpressionPreset;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Expression {
    Happy,
    Angry,
    Sad,
    Relaxed,
    Surprised,
    Blink,
    BlinkLeft,
    BlinkRight,
    Aa,
    Ih,
    Ou,
    Ee,
    Oh,
}

pub const EXPRESSION_COUNT: usize = 13;

impl Expression {
    pub const ALL: [Self; EXPRESSION_COUNT] = [
        Self::Happy,
        Self::Angry,
        Self::Sad,
        Self::Relaxed,
        Self::Surprised,
        Self::Blink,
        Self::BlinkLeft,
        Self::BlinkRight,
        Self::Aa,
        Self::Ih,
        Self::Ou,
        Self::Ee,
        Self::Oh,
    ];

    pub const MOODS: [Self; 5] = [
        Self::Happy,
        Self::Angry,
        Self::Sad,
        Self::Relaxed,
        Self::Surprised,
    ];

    pub const BLINKS: [Self; 3] = [Self::Blink, Self::BlinkLeft, Self::BlinkRight];

    pub const VOWELS: [Self; 5] = [Self::Aa, Self::Ih, Self::Ou, Self::Ee, Self::Oh];

    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Happy => "happy",
            Self::Angry => "angry",
            Self::Sad => "sad",
            Self::Relaxed => "relaxed",
            Self::Surprised => "surprised",
            Self::Blink => "blink",
            Self::BlinkLeft => "blinkLeft",
            Self::BlinkRight => "blinkRight",
            Self::Aa => "aa",
            Self::Ih => "ih",
            Self::Ou => "ou",
            Self::Ee => "ee",
            Self::Oh => "oh",
        }
    }

    #[must_use]
    pub fn recognize(morph: &str) -> Option<Self> {
        ExpressionPreset::recognize(morph).and_then(Self::from_preset)
    }

    pub(crate) fn from_preset(preset: ExpressionPreset) -> Option<Self> {
        Some(match preset {
            ExpressionPreset::Happy => Self::Happy,
            ExpressionPreset::Angry => Self::Angry,
            ExpressionPreset::Sad => Self::Sad,
            ExpressionPreset::Relaxed => Self::Relaxed,
            ExpressionPreset::Surprised => Self::Surprised,
            ExpressionPreset::Blink => Self::Blink,
            ExpressionPreset::BlinkLeft => Self::BlinkLeft,
            ExpressionPreset::BlinkRight => Self::BlinkRight,
            ExpressionPreset::Aa => Self::Aa,
            ExpressionPreset::Ih => Self::Ih,
            ExpressionPreset::Ou => Self::Ou,
            ExpressionPreset::Ee => Self::Ee,
            ExpressionPreset::Oh => Self::Oh,
            ExpressionPreset::LookUp
            | ExpressionPreset::LookDown
            | ExpressionPreset::LookLeft
            | ExpressionPreset::LookRight
            | ExpressionPreset::Neutral => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphWeights {
    weights: BTreeMap<String, f32>,
}

impl MorphWeights {
    #[must_use]
    pub fn weight(&self, morph: &str) -> f32 {
        self.weights.get(morph).copied().unwrap_or(0.0)
    }

    #[must_use]
    pub fn holds(&self, morph: &str) -> bool {
        self.weights.contains_key(morph)
    }

    pub fn set(&mut self, morph: &str, weight: f32) {
        match self.weights.get_mut(morph) {
            Some(slot) => *slot = weight,
            None => {
                self.weights.insert(morph.to_owned(), weight);
            }
        }
    }

    pub fn forget(&mut self, morph: &str) {
        self.weights.remove(morph);
    }

    pub fn overlay(&mut self, over: &Self) {
        for (morph, weight) in over.iter() {
            self.set(morph, weight);
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.weights.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, f32)> {
        self.weights
            .iter()
            .map(|(morph, weight)| (morph.as_str(), *weight))
    }
}

impl FromIterator<(String, f32)> for MorphWeights {
    fn from_iter<I: IntoIterator<Item = (String, f32)>>(weights: I) -> Self {
        Self {
            weights: weights.into_iter().collect(),
        }
    }
}
