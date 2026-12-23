use std::ops::{AddAssign, Range, SubAssign};

use rikka_sum_tree::SumTree;

const OVERSCAN: f32 = 0.5;

#[derive(Debug, Default)]
pub(crate) struct Spans {
    bands: SumTree<Weighed>,
    estimate: f32,
    average: f32,
    fixed: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved {
    pub(crate) was: usize,
    pub(crate) now: usize,
}

impl Spans {
    pub(crate) fn adopt(&mut self, count: usize, estimate: f32, fixed: Option<f32>) {
        self.estimate = estimate.max(1.0);
        if self.fixed != fixed {
            self.fixed = fixed;
            self.bands = SumTree::default();
        }
        let held = self.bands.len();
        if held != count {
            match held < count {
                true => self.bands.splice(held..held, guessed(count - held)),
                false => self.bands.splice(count..held, []),
            }
            self.settle_average();
        }
    }

    pub(crate) fn remap(
        &mut self,
        count: usize,
        window: &Range<usize>,
        ends: Option<(Moved, Moved)>,
        pairs: impl Iterator<Item = Moved>,
    ) {
        let carried: Vec<(usize, Weighed)> = pairs
            .filter_map(|pair| Some((pair.now, self.bands.get(pair.was)?)))
            .collect();
        match ends {
            Some((first, last)) => self.shift(count, window, first, last),
            None => self.bands = guessed(count).collect(),
        }
        for (now, band) in carried {
            self.bands.set(now, band);
        }
        self.settle_average();
    }

    fn shift(&mut self, count: usize, window: &Range<usize>, first: Moved, last: Moved) {
        let held = self.bands.len();
        let head = first.now as isize - first.was as isize;
        let tail = last.now as isize - last.was as isize;
        let middle_start = (window.start as isize + head).max(0) as usize;
        let middle_end = ((window.end as isize + tail) as usize).min(count);
        let kept_end = match middle_end < count {
            true => (count as isize - tail).clamp(window.end as isize, held as isize) as usize,
            false => window.end,
        };
        let filled = count - middle_end - (kept_end - window.end);
        self.bands.splice(kept_end..held, guessed(filled));
        self.bands
            .splice(window.clone(), guessed(middle_end - middle_start));
        match head >= 0 {
            true => self.bands.splice(0..0, guessed(head as usize)),
            false => self
                .bands
                .splice(0..head.unsigned_abs().min(window.start), []),
        }
    }

    pub(crate) fn measures(&self) -> bool {
        self.fixed.is_none()
    }

    pub(crate) fn is_guessed(&self, index: usize) -> bool {
        self.measures() && self.bands.get(index) == Some(Weighed::GUESSED)
    }

    pub(crate) fn forget(&mut self) {
        if !self.measures() {
            return;
        }
        self.bands = guessed(self.bands.len()).collect();
        self.settle_average();
    }

    pub(crate) fn measured(&mut self, index: usize, height: f32) -> bool {
        if !self.measures() {
            return false;
        }
        let measured = Weighed::measured(height);
        match self.bands.get(index) {
            Some(band) if band != measured => {
                self.bands.set(index, measured);
                self.settle_average();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.bands.len()
    }

    pub(crate) fn top(&self, index: usize) -> f32 {
        match self.fixed {
            Some(height) => index.min(self.count()) as f32 * height,
            None => self.bands.before(index).height(f64::from(self.average)) as f32,
        }
    }

    pub(crate) fn height(&self, index: usize) -> f32 {
        self.top(index + 1) - self.top(index)
    }

    pub(crate) fn content(&self) -> f32 {
        self.top(self.count())
    }

    pub(crate) fn page(&self, room: f32) -> usize {
        let step = match self.fixed {
            Some(height) => height,
            None => self.average.max(1.0),
        };
        ((room / step.max(1.0)).floor() as usize).max(1)
    }

    pub(crate) fn visible(&self, offset: f32, room: f32) -> Range<usize> {
        let count = self.count();
        if count == 0 {
            return 0..0;
        }
        let start = self.at(offset);
        let end = self.at(offset + room.max(0.0)) + 1;
        start..end.min(count).max(start)
    }

    pub(crate) fn visible_range(&self, offset: f32, room: f32) -> Range<usize> {
        let room = room.max(0.0);
        let overscan = room * OVERSCAN;
        self.visible((offset - overscan).max(0.0), room + overscan * 2.0)
    }

    pub(crate) fn at(&self, down: f32) -> usize {
        let last = self.count().saturating_sub(1);
        match self.fixed {
            Some(height) => ((down / height.max(1.0)).floor().max(0.0) as usize).min(last),
            None => {
                let (down, average) = (f64::from(down.max(0.0)), f64::from(self.average));
                let (band, _) = self.bands.find(|above| above.height(average) <= down);
                band.min(last)
            }
        }
    }

    fn settle_average(&mut self) {
        let total = self.bands.total();
        let counted = self.bands.len() as i64 - total.guessed;
        if counted > 0 {
            self.average = (total.measured / counted as f64) as f32;
        } else if self.average <= 0.0 {
            self.average = self.estimate;
        }
    }
}

fn guessed(count: usize) -> impl Iterator<Item = Weighed> {
    std::iter::repeat_n(Weighed::GUESSED, count)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Weighed {
    measured: f64,
    guessed: i64,
}

impl Weighed {
    const GUESSED: Weighed = Weighed {
        measured: 0.0,
        guessed: 1,
    };

    fn measured(height: f32) -> Weighed {
        Weighed {
            measured: f64::from(height),
            guessed: 0,
        }
    }

    fn height(self, average: f64) -> f64 {
        self.measured + self.guessed as f64 * average
    }
}

impl AddAssign for Weighed {
    fn add_assign(&mut self, other: Weighed) {
        self.measured += other.measured;
        self.guessed += other.guessed;
    }
}

impl SubAssign for Weighed {
    fn sub_assign(&mut self, other: Weighed) {
        self.measured -= other.measured;
        self.guessed -= other.guessed;
    }
}
