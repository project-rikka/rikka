use rikka_app::prelude::*;

use crate::performance::history::{History, SPAN};

pub(crate) fn trace(history: &History, scale: f32, colour: Color) -> Sparkline {
    sparkline(unit(history.samples(), scale), SPAN, colour).rolling(history.recorded())
}

pub(crate) fn unit(samples: &[f32], scale: f32) -> impl Iterator<Item = f32> + '_ {
    samples.iter().map(move |value| match scale > 0.0 {
        true => value / scale,
        false => 0.0,
    })
}
