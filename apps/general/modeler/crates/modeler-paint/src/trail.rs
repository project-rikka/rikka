use glam::Vec2;

/// A sample of a pointer: where it is on the screen and how hard it is pressed.
type Sample = (Vec2, f32);

/// Smooths the way of a pointer: the line bends through the middles between its samples.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    last: Option<Sample>,
    middle: Option<Sample>,
}

fn between(one: Sample, other: Sample, share: f32) -> Sample {
    (
        one.0.lerp(other.0, share),
        one.1 + (other.1 - one.1) * share,
    )
}

fn bent(ends: [Sample; 2], over: Sample, step: f32) -> Vec<Sample> {
    let length = ends[0].0.distance(over.0) + over.0.distance(ends[1].0);
    let count = (length / step.max(0.25)).ceil().max(1.0) as u32;
    (1..=count)
        .map(|at| {
            let share = at as f32 / count as f32;
            between(
                between(ends[0], over, share),
                between(over, ends[1], share),
                share,
            )
        })
        .collect()
}

impl Trail {
    /// Goes on to a sample, and answers the places on the way there, at most `step` apart.
    pub fn go(&mut self, at: Vec2, pressure: f32, step: f32) -> Vec<(Vec2, f32)> {
        let sample = (at, pressure);
        let Some(last) = self.last.replace(sample) else {
            self.middle = Some(sample);
            return vec![sample];
        };
        let middle = between(last, sample, 0.5);
        let start = self.middle.replace(middle).unwrap_or(last);
        bent([start, middle], last, step)
    }

    /// The rest of the way, once the pointer has stopped.
    pub fn end(&mut self, step: f32) -> Vec<(Vec2, f32)> {
        match (self.middle.take(), self.last.take()) {
            (Some(middle), Some(last)) if middle != last => {
                bent([middle, last], between(middle, last, 0.5), step)
            }
            _ => Vec::new(),
        }
    }
}
