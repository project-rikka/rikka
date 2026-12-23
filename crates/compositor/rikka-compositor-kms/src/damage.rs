use crate::rect::Rect;

pub(crate) const MAX_RECTS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Damage {
    rects: [Rect; MAX_RECTS],
    len: usize,
}

impl Damage {
    pub(crate) const WHOLE: Damage = Damage {
        rects: [Rect::sized(0, 0); MAX_RECTS],
        len: 0,
    };

    pub(crate) fn is_whole(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn join(&mut self, other: &Damage) {
        if self.is_whole() || other.is_whole() {
            *self = Self::WHOLE;
            return;
        }
        for rect in other.rects() {
            self.add(*rect);
        }
    }

    pub(crate) fn add(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        if self.len < MAX_RECTS {
            self.rects[self.len] = rect;
            self.len += 1;
            return;
        }
        let grown = |at: usize| {
            let held = &self.rects[at];
            held.union(&rect).area() - held.area()
        };
        let at = (0..MAX_RECTS).min_by_key(|at| grown(*at)).unwrap_or(0);
        self.rects[at] = self.rects[at].union(&rect);
    }

    pub(crate) fn rects(&self) -> &[Rect] {
        &self.rects[..self.len]
    }
}
