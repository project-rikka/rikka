pub(crate) struct Planes {
    planes: Vec<Vec<f32>>,
}

impl Planes {
    pub(crate) fn new(channels: usize) -> Planes {
        Planes {
            planes: vec![Vec::new(); channels],
        }
    }

    pub(crate) fn as_slice(&self) -> &[Vec<f32>] {
        &self.planes
    }

    pub(crate) fn frames(&self) -> usize {
        self.planes[0].len()
    }

    pub(crate) fn restart(&mut self, silence: usize) {
        for plane in &mut self.planes {
            plane.clear();
            plane.resize(silence, 0.0);
        }
    }

    pub(crate) fn reserve(&mut self, frames: usize) {
        for plane in &mut self.planes {
            plane.reserve(frames.saturating_sub(plane.len()));
        }
    }

    pub(crate) fn push_interleaved(&mut self, samples: &[f32]) {
        match self.planes.as_mut_slice() {
            [mono] => mono.extend_from_slice(samples),
            [left, right] => {
                let (frames, _) = samples.as_chunks::<2>();
                let start = left.len();
                left.resize(start + frames.len(), 0.0);
                right.resize(start + frames.len(), 0.0);
                let targets = left[start..].iter_mut().zip(&mut right[start..]);
                for ((left, right), [l, r]) in targets.zip(frames) {
                    *left = *l;
                    *right = *r;
                }
            }
            planes => {
                let channels = planes.len();
                let start = planes[0].len();
                let frames = samples.len() / channels;
                for plane in planes.iter_mut() {
                    plane.resize(start + frames, 0.0);
                }
                for (frame, values) in samples.chunks_exact(channels).enumerate() {
                    for (plane, value) in planes.iter_mut().zip(values) {
                        plane[start + frame] = *value;
                    }
                }
            }
        }
    }

    pub(crate) fn pad(&mut self, silence: usize) {
        for plane in &mut self.planes {
            plane.resize(plane.len() + silence, 0.0);
        }
    }

    pub(crate) fn discard(&mut self, frames: usize) {
        for plane in &mut self.planes {
            plane.drain(..frames);
        }
    }
}
