/// Rises smoothly from 0 at `from` to 1 at `to`, resting at both ends.
#[must_use]
pub fn smoothstep((from, to): (f32, f32), value: f32) -> f32 {
    let along = ((value - from) / (to - from)).clamp(0.0, 1.0);
    along * along * (3.0 - 2.0 * along)
}
