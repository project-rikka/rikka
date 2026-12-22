use rikka_model_core::Instance;
use rikka_physics_tailor::{Handling, Wind};

use crate::ticker::Tick;

pub trait LivePose {
    fn pose(&mut self, tick: Tick) -> LiveInputs<'_>;
}

#[must_use]
#[derive(Clone, Debug)]
pub struct LiveInputs<'a> {
    pub(crate) wind: Wind,
    pub(crate) figures: Vec<(usize, &'a Instance)>,
    pub(crate) handling: Vec<(usize, Handling)>,
}

impl Default for LiveInputs<'_> {
    fn default() -> Self {
        Self {
            wind: Wind::CALM,
            figures: Vec::new(),
            handling: Vec::new(),
        }
    }
}

impl<'a> LiveInputs<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn wind(mut self, wind: Wind) -> Self {
        self.wind = wind;
        self
    }

    pub fn figure(mut self, figure: usize, instance: &'a Instance) -> Self {
        self.figures.push((figure, instance));
        self
    }

    pub fn figures(mut self, figures: impl IntoIterator<Item = (usize, &'a Instance)>) -> Self {
        self.figures.extend(figures);
        self
    }

    pub fn handling(mut self, handling: impl IntoIterator<Item = (usize, Handling)>) -> Self {
        self.handling.extend(handling);
        self
    }
}
