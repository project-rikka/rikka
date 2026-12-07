use rikka_colorimetry::{Chromaticity, Primaries};

pub const NEUTRAL_KELVIN: f64 = 6500.0;

const NEUTRAL: [f64; 3] = [1.0; 3];

pub fn gains(kelvin: f64, primaries: &Primaries) -> [f64; 3] {
    if kelvin >= NEUTRAL_KELVIN {
        return NEUTRAL;
    }
    let white = |kelvin| primaries.white_gains(Chromaticity::planckian(kelvin));
    let (Some(warm), Some(neutral)) = (white(kelvin), white(NEUTRAL_KELVIN)) else {
        return NEUTRAL;
    };
    let relative: [f64; 3] = std::array::from_fn(|channel| warm[channel] / neutral[channel]);
    let brightest = relative.into_iter().fold(0.0, f64::max);
    match brightest > 0.0 {
        true => relative.map(|gain| gain / brightest),
        false => NEUTRAL,
    }
}
