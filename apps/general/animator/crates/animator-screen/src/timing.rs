#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub start: f32,
    pub speed: f32,
    pub looping: bool,
    pub trim_in: f32,
    pub trim_out: f32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            start: 0.0,
            speed: 1.0,
            looping: false,
            trim_in: 0.0,
            trim_out: 0.0,
        }
    }
}

impl Timing {
    #[must_use]
    pub fn local(&self, time: f32, duration: Option<f32>) -> Option<f32> {
        if time < self.start {
            return None;
        }
        let first = self.trim_in.max(0.0);
        let end = match self.trim_out > first {
            true => duration.map_or(self.trim_out, |duration| self.trim_out.min(duration)),
            false => duration.unwrap_or(f32::INFINITY),
        };
        let span = end - first;
        if span <= 0.0 {
            return Some(first.min(end.max(0.0)));
        }
        let elapsed = (time - self.start) * self.speed.max(0.0);
        let local = match self.looping && span.is_finite() {
            true => first + elapsed.rem_euclid(span),
            false => (first + elapsed).min(end),
        };
        Some(local)
    }
}
