use std::f64::consts::TAU;

const NANOS_PER_SECOND: f64 = 1e9;
const WIDE_BANDWIDTH: f64 = 0.128;
const NARROW_BANDWIDTH: f64 = 0.016;
const SETTLING_SECONDS: f64 = 1.0;
const RESYNC_SECONDS: f64 = 0.1;
const LARGEST_ERROR_SECONDS: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playhead {
    pub position: u64,
    pub at: u64,
}

impl Playhead {
    #[must_use]
    pub fn heard_at(&self, at: u64, rate: u32) -> f64 {
        let elapsed = at as f64 - self.at as f64;
        self.position as f64 + elapsed * f64::from(rate) / NANOS_PER_SECOND
    }
}

#[derive(Debug, Clone)]
pub struct Follower {
    channels: usize,
    rate: f64,
    backlog: Backlog,
    next: Option<u64>,
    loop_filter: LoopFilter,
    settling: f64,
}

impl Follower {
    #[must_use]
    pub fn new(channels: u16, rate: u32, capacity: usize) -> Follower {
        let channels = usize::from(channels.max(1));
        Follower {
            channels,
            rate: f64::from(rate.max(1)),
            backlog: Backlog::new(channels, capacity.max(1)),
            next: None,
            loop_filter: LoopFilter::default(),
            settling: 0.0,
        }
    }

    pub fn hear(&mut self, first: u64, samples: &[f32]) {
        self.backlog.hear(first, samples);
    }

    pub fn fill(&mut self, due: Option<f64>, out: &mut [f32]) -> f64 {
        let frames = out.len() / self.channels;
        let Some(due) = due else {
            out.fill(0.0);
            self.next = None;
            return 1.0;
        };
        let (next, correction) = match self.next {
            Some(next) if (due - next as f64).abs() <= RESYNC_SECONDS * self.rate => {
                (next, self.track(due - next as f64, frames))
            }
            _ => (self.resync(due, frames), 1.0),
        };
        self.backlog.read(next, out);
        self.next = Some(next + frames as u64);
        correction
    }

    fn resync(&mut self, due: f64, frames: usize) -> u64 {
        self.loop_filter = LoopFilter::default();
        self.loop_filter
            .set_bandwidth(WIDE_BANDWIDTH, frames, self.rate);
        self.settling = SETTLING_SECONDS * self.rate;
        due.max(0.0).round() as u64
    }

    fn track(&mut self, error: f64, frames: usize) -> f64 {
        let largest = LARGEST_ERROR_SECONDS * self.rate;
        let correction = self.loop_filter.update(error.clamp(-largest, largest));
        if self.settling > 0.0 {
            self.settling -= frames as f64;
            if self.settling <= 0.0 {
                self.loop_filter
                    .set_bandwidth(NARROW_BANDWIDTH, frames, self.rate);
            }
        }
        correction
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LoopFilter {
    z1: f64,
    z2: f64,
    z3: f64,
    w0: f64,
    w1: f64,
    w2: f64,
}

impl LoopFilter {
    fn set_bandwidth(&mut self, bandwidth: f64, period: usize, rate: f64) {
        let period = period.max(1) as f64;
        let w = TAU * bandwidth * period / rate;
        self.w0 = 1.0 - (-20.0 * w).exp();
        self.w1 = w * 1.5 / period;
        self.w2 = w / 1.5;
    }

    fn update(&mut self, error: f64) -> f64 {
        self.z1 += self.w0 * (self.w1 * error - self.z1);
        self.z2 += self.w0 * (self.z1 - self.z2);
        self.z3 += self.w2 * self.z2;
        1.0 - (self.z2 + self.z3)
    }
}

#[derive(Debug, Clone)]
struct Backlog {
    channels: usize,
    capacity: u64,
    samples: Vec<f32>,
    start: u64,
    end: u64,
}

impl Backlog {
    fn new(channels: usize, capacity: usize) -> Backlog {
        Backlog {
            channels,
            capacity: capacity as u64,
            samples: vec![0.0; capacity * channels],
            start: 0,
            end: 0,
        }
    }

    fn hear(&mut self, first: u64, samples: &[f32]) {
        let frames = (samples.len() / self.channels) as u64;
        if first < self.start || first > self.end + self.capacity {
            self.start = first;
            self.end = first;
        }
        while self.end < first {
            self.put(self.end, None);
            self.end += 1;
        }
        let fresh = self.end.max(first);
        for at in fresh..first + frames {
            let offset = (at - first) as usize * self.channels;
            self.put(at, Some(&samples[offset..offset + self.channels]));
        }
        self.end = self.end.max(first + frames);
        self.start = self.start.max(self.end.saturating_sub(self.capacity));
    }

    fn read(&mut self, from: u64, out: &mut [f32]) {
        for (index, frame) in out.chunks_exact_mut(self.channels).enumerate() {
            let at = from + index as u64;
            if (self.start..self.end).contains(&at) {
                let slot = self.slot(at);
                frame.copy_from_slice(&self.samples[slot..slot + self.channels]);
            } else {
                frame.fill(0.0);
            }
        }
        let consumed = from + (out.len() / self.channels) as u64;
        self.start = consumed.clamp(self.start, self.end);
    }

    fn put(&mut self, at: u64, frame: Option<&[f32]>) {
        let slot = self.slot(at);
        let target = &mut self.samples[slot..slot + self.channels];
        match frame {
            Some(frame) => target.copy_from_slice(frame),
            None => target.fill(0.0),
        }
    }

    fn slot(&self, at: u64) -> usize {
        (at % self.capacity) as usize * self.channels
    }
}
