pub const QUANTUM: usize = 128;

pub(crate) static RAMP: [f32; QUANTUM] = ramp(false);

pub(crate) static FALL: [f32; QUANTUM] = ramp(true);

const fn ramp(falling: bool) -> [f32; QUANTUM] {
    let mut values = [0.0; QUANTUM];
    let mut index = 0;
    while index < QUANTUM {
        let rising = (index + 1) as f32 / QUANTUM as f32;
        values[index] = if falling { 1.0 - rising } else { rising };
        index += 1;
    }
    values
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glide<const N: usize> {
    from: [f32; N],
    to: [f32; N],
}

impl<const N: usize> Glide<N> {
    pub(crate) const SILENT: Glide<N> = Glide {
        from: [0.0; N],
        to: [0.0; N],
    };

    pub(crate) fn retarget(&mut self, target: [f32; N], snap: bool) {
        self.from = if snap { target } else { self.to };
        self.to = target;
    }

    #[inline]
    pub(crate) fn at(&self, phase: usize) -> [f32; N] {
        if self.from == self.to {
            return self.to;
        }
        std::array::from_fn(|index| self.from[index] * FALL[phase] + self.to[index] * RAMP[phase])
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Segment {
    pub(crate) start: usize,
    pub(crate) phase: usize,
    pub(crate) len: usize,
}

impl Segment {
    pub(crate) fn begins_quantum(&self) -> bool {
        self.phase == 0
    }

    pub(crate) fn frames(&self) -> impl Iterator<Item = (usize, usize)> {
        (0..self.len).map(|offset| (self.start + offset, self.phase + offset))
    }
}

pub(crate) fn split(phase: &mut usize, frames: usize, mut segment: impl FnMut(Segment)) {
    let mut start = 0;
    while start < frames {
        let len = (QUANTUM - *phase).min(frames - start);
        segment(Segment {
            start,
            phase: *phase,
            len,
        });
        start += len;
        *phase = (*phase + len) % QUANTUM;
    }
}

#[inline]
pub(crate) fn crossfade(leaving: f32, arriving: f32, phase: usize) -> f32 {
    leaving * FALL[phase] + arriving * RAMP[phase]
}
