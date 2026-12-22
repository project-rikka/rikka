use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(2);
const MOST_KEPT: usize = 512;
const COVERED: f64 = 0.95;

#[derive(Debug)]
pub(crate) struct Transits {
    epoch: Instant,
    clock: Option<(u32, i64)>,
    recent: VecDeque<(Instant, i64)>,
    fastest_us: i64,
    jitter_us: i64,
    ranked: Vec<i64>,
}

impl Transits {
    pub(crate) fn new(epoch: Instant) -> Transits {
        Transits {
            epoch,
            clock: None,
            recent: VecDeque::new(),
            fastest_us: 0,
            jitter_us: 0,
            ranked: Vec::new(),
        }
    }

    pub(crate) fn observe(&mut self, captured_us: u32, now: Instant) -> i64 {
        let captured = match self.clock {
            Some((last, unwrapped)) => unwrapped + i64::from(captured_us.wrapping_sub(last) as i32),
            None => i64::from(captured_us),
        };
        self.clock = Some((captured_us, captured));
        while self.recent.len() >= MOST_KEPT
            || self
                .recent
                .front()
                .is_some_and(|(at, _)| now.saturating_duration_since(*at) > WINDOW)
        {
            self.recent.pop_front();
        }
        let arrived = now.saturating_duration_since(self.epoch).as_micros() as i64;
        self.recent.push_back((now, arrived - captured));
        self.ranked.clear();
        self.ranked
            .extend(self.recent.iter().map(|(_, transit)| *transit));
        let covered = ((self.ranked.len() - 1) as f64 * COVERED).round() as usize;
        let (faster, usual, _) = self.ranked.select_nth_unstable(covered);
        self.fastest_us = faster.iter().copied().min().unwrap_or(*usual);
        self.jitter_us = *usual - self.fastest_us;
        captured
    }

    pub(crate) fn jitter_us(&self) -> f64 {
        self.jitter_us as f64
    }

    pub(crate) fn expected(&self, captured: i64) -> Instant {
        self.epoch + Duration::from_micros((captured + self.fastest_us).max(0) as u64)
    }
}
