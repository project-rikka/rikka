pub const SILENCE_DB: f32 = -60.0;

#[must_use]
pub fn amplitude(decibels: f32) -> f32 {
    match decibels <= SILENCE_DB {
        true => 0.0,
        false => 10f32.powf(decibels / 20.0),
    }
}

#[must_use]
pub fn decibels(amplitude: f32) -> f32 {
    match amplitude > 0.0 {
        true => 20.0 * amplitude.log10(),
        false => SILENCE_DB,
    }
}
