use std::time::Duration;

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{DONE, Reply, User, performance_counter, performance_counter_at};
use rikka_sync::Mutex;

use crate::swapchain::{refresh_rate, screen};

#[derive(Clone, Copy, Debug)]
struct Beat {
    at: i64,
    count: u32,
}

static LAST: Mutex<Beat> = Mutex::new(Beat { at: 0, count: 0 });

impl Beat {
    fn count_at(self, at: i64) -> u32 {
        let (since, period) = (at - self.at, period());
        let more = (since + period / 2).div_euclid(period);
        self.count.wrapping_add(more as u32)
    }
}

pub(crate) fn note(at: Duration) {
    let at = performance_counter_at(at.as_nanos() as u64);
    let mut last = LAST.lock();
    if at > last.at {
        *last = Beat {
            at,
            count: last.count_at(at),
        };
    }
}

pub(crate) fn count_at(at: i64) -> u32 {
    let last = *LAST.lock();
    last.count_at(at)
}

fn period() -> i64 {
    const FREQUENCY: i64 = 10_000_000;
    const THOUSANDTHS: i64 = 1000;
    FREQUENCY * THOUSANDTHS / i64::from(refresh_rate())
}

fn elapsed() -> i64 {
    (performance_counter() - LAST.lock().at).rem_euclid(period())
}

/// Returns when the screen begins its next refresh.
pub fn wait_for_beat() {
    const NANOSECONDS: u64 = 100;
    let left = (period() - elapsed()) as u64;
    std::thread::sleep(Duration::from_nanos(left * NANOSECONDS));
}

pub(crate) fn wait(_request: u64) -> Reply {
    wait_for_beat();
    DONE
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Line {
    adapter: u32,
    source: u32,
    is_between: u8,
    padding: [u8; 3],
    line: u32,
}

unsafe impl Plain for Line {}

pub(crate) fn line(request: User<Line>) -> Reply {
    const USUAL_HEIGHT: u32 = 1080;
    let height = screen().map_or(USUAL_HEIGHT, |screen| screen.mode().height);
    let all = i64::from(height + height / 8);
    let line = (elapsed() * all / period()) as u32;
    request.write(Line {
        is_between: (line >= height).into(),
        line,
        ..request.read()?
    })?;
    DONE
}
