use rikka_types::Point;

#[derive(Clone, Debug)]
pub struct Monotone {
    knots: Vec<Point>,
    tangents: Vec<f32>,
}

#[derive(Debug)]
pub struct Tracer<'a> {
    curve: &'a Monotone,
    segment: usize,
}

impl Monotone {
    #[must_use]
    pub fn through(knots: Vec<Point>) -> Monotone {
        let secants: Vec<f32> = knots
            .windows(2)
            .map(|pair| (pair[1].y - pair[0].y) / (pair[1].x - pair[0].x))
            .collect();
        let tangents = (0..knots.len())
            .map(|index| match (index.checked_sub(1), secants.get(index)) {
                (Some(before), Some(after)) => steffen(secants[before], *after),
                (Some(before), None) => secants[before],
                (None, Some(after)) => *after,
                (None, None) => 0.0,
            })
            .collect();
        Monotone { knots, tangents }
    }

    #[must_use]
    pub fn extent(&self) -> Option<(f32, f32)> {
        match self.knots.as_slice() {
            [first, .., last] => Some((first.x, last.x)),
            _ => None,
        }
    }

    #[must_use]
    pub fn tracer(&self) -> Tracer<'_> {
        Tracer {
            curve: self,
            segment: 0,
        }
    }

    pub fn samples(&self, step: f32) -> impl Iterator<Item = Point> + '_ {
        let extent = self.extent().filter(|_| step.is_finite() && step > 0.0);
        extent.into_iter().flat_map(move |(start, end)| {
            let count = ((end - start) / step).ceil() as usize;
            let mut tracer = self.tracer();
            (0..=count).map(move |index| {
                let x = (start + step * index as f32).min(end);
                Point::new(x, tracer.y_at(x))
            })
        })
    }
}

impl Tracer<'_> {
    pub fn y_at(&mut self, x: f32) -> f32 {
        let Monotone { knots, tangents } = self.curve;
        match knots.len() {
            0 => return 0.0,
            1 => return knots[0].y,
            _ => {}
        }
        while self.segment + 2 < knots.len() && knots[self.segment + 1].x <= x {
            self.segment += 1;
        }
        let at = self.segment;
        let (left, right) = (knots[at], knots[at + 1]);
        let width = right.x - left.x;
        let t = ((x - left.x) / width).clamp(0.0, 1.0);
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * left.y
            + (t3 - 2.0 * t2 + t) * width * tangents[at]
            + (3.0 * t2 - 2.0 * t3) * right.y
            + (t3 - t2) * width * tangents[at + 1]
    }
}

fn steffen(before: f32, after: f32) -> f32 {
    if before * after <= 0.0 {
        return 0.0;
    }
    let mean = (before + after) / 2.0;
    before.signum() * before.abs().min(after.abs()).min(mean.abs() / 2.0) * 2.0
}
