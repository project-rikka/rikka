/// Writes a fraction as a whole percentage, clamped to 0% through 100%.
#[must_use]
pub fn percent(fraction: f32) -> String {
    format!("{}%", (fraction.clamp(0.0, 1.0) * 100.0).round() as u8)
}
