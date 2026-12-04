use glam::Vec3;
use rikka_simd::Level;

use crate::convolve::convolve;
use crate::hrtf::{Filter, Hrtf};
use crate::locate::Selection;
use crate::quantum::{QUANTUM, crossfade};

pub(crate) type Block = [[f32; QUANTUM]; 2];

pub(crate) struct Binaural {
    hrtf: Hrtf,
    level: Level,
    history: Vec<f32>,
    filters: [Filter; 2],
    current: usize,
    fading: bool,
    selection: Option<Selection>,
    primed: bool,
}

impl Binaural {
    pub(crate) fn new(hrtf: Hrtf) -> Binaural {
        Binaural {
            level: Level::detect(),
            history: vec![0.0; hrtf.taps() - 1 + QUANTUM],
            filters: [hrtf.filter(), hrtf.filter()],
            current: 0,
            fading: false,
            selection: None,
            primed: false,
            hrtf,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.history.fill(0.0);
        self.fading = false;
        self.selection = None;
        self.primed = false;
    }

    pub(crate) fn begin(&mut self, direction: Vec3, active: bool) {
        if self.primed {
            self.history.copy_within(QUANTUM.., 0);
        }
        self.primed = true;
        if self.fading {
            self.current = 1 - self.current;
            self.fading = false;
        }
        if !active {
            self.selection = None;
            return;
        }
        let selection = self.hrtf.select(direction);
        match self.selection {
            None => self.hrtf.blend(&selection, &mut self.filters[self.current]),
            Some(previous) if previous != selection => {
                self.hrtf
                    .blend(&selection, &mut self.filters[1 - self.current]);
                self.fading = true;
            }
            Some(_) => {}
        }
        self.selection = Some(selection);
    }

    pub(crate) fn feed(&mut self, phase: usize, mono: &[f32]) {
        let at = self.hrtf.taps() - 1 + phase;
        self.history[at..at + mono.len()].copy_from_slice(mono);
    }

    pub(crate) fn render(&self, phase: usize, len: usize, block: &mut Block) {
        let history = &self.history[phase..];
        let current = &self.filters[self.current];
        for (ear, output) in block.iter_mut().enumerate() {
            convolve(
                self.level,
                &current.reversed[ear],
                history,
                &mut output[..len],
            );
        }
        if !self.fading {
            return;
        }
        let next = &self.filters[1 - self.current];
        let mut arriving = [0.0; QUANTUM];
        for (ear, output) in block.iter_mut().enumerate() {
            convolve(
                self.level,
                &next.reversed[ear],
                history,
                &mut arriving[..len],
            );
            for (offset, (sample, arriving)) in output[..len].iter_mut().zip(&arriving).enumerate()
            {
                *sample = crossfade(*sample, *arriving, phase + offset);
            }
        }
    }
}
