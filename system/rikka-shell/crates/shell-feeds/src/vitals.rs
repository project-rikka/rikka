use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_format::format_bytes;
use rikka_sysmon::Vitals;
use rikka_ui::{Label, tr};

pub const SAMPLES: usize = 60;

pub const RECEIVE: char = '\u{2193}';

pub const SEND: char = '\u{2191}';

const GAP: Duration = Duration::from_secs(5);
const QUIET_RATE: f32 = 64.0 * 1024.0;
const HOTTEST: f32 = 100.0;
const KIBI: f32 = 1024.0;
const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trace {
    Cpu,
    Memory,
    Gpu,
    Temperature,
    Receive,
    Send,
    Io,
}

const TRACES: [Trace; 7] = [
    Trace::Cpu,
    Trace::Memory,
    Trace::Gpu,
    Trace::Temperature,
    Trace::Receive,
    Trace::Send,
    Trace::Io,
];

#[derive(Debug, Default)]
pub struct History {
    vitals: Option<Arc<Vitals>>,
    at: Option<Instant>,
    traces: [VecDeque<f32>; TRACES.len()],
    recorded: u64,
}

impl History {
    #[must_use]
    pub fn vitals(&self) -> Option<&Vitals> {
        self.vitals.as_deref()
    }

    pub fn record(&mut self, vitals: Arc<Vitals>) -> bool {
        let latest = self
            .vitals
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &vitals));
        if latest || vitals.memory.total == 0 {
            return false;
        }
        let now = Instant::now();
        if self.at.is_some_and(|at| now.duration_since(at) > GAP) {
            self.traces.iter_mut().for_each(VecDeque::clear);
        }
        self.at = Some(now);
        for (trace, samples) in TRACES.iter().zip(&mut self.traces) {
            if samples.len() == SAMPLES {
                samples.pop_front();
            }
            samples.push_back(reading(*trace, &vitals));
        }
        self.recorded += 1;
        self.vitals = Some(vitals);
        true
    }

    #[must_use]
    pub fn recorded(&self) -> u64 {
        self.recorded
    }

    #[must_use]
    pub fn trace(&self, trace: Trace) -> Vec<f32> {
        let samples = &self.traces[trace as usize];
        match trace {
            Trace::Cpu | Trace::Memory | Trace::Gpu | Trace::Temperature => {
                samples.iter().copied().collect()
            }
            Trace::Receive | Trace::Send | Trace::Io => {
                let top = samples.iter().copied().fold(QUIET_RATE, f32::max);
                samples.iter().map(|rate| rate / top).collect()
            }
        }
    }
}

fn reading(trace: Trace, vitals: &Vitals) -> f32 {
    match trace {
        Trace::Cpu => vitals.cpu.usage,
        Trace::Memory => vitals.memory.fraction(),
        Trace::Gpu => vitals.main_gpu().map_or(0.0, |gpu| gpu.usage),
        Trace::Temperature => vitals.cpu_temperature().map_or(0.0, heat),
        Trace::Receive => vitals.traffic().receive,
        Trace::Send => vitals.traffic().send,
        Trace::Io => {
            let io = vitals.io();
            io.read + io.write
        }
    }
}

#[must_use]
pub fn heat(celsius: f32) -> f32 {
    (celsius / HOTTEST).clamp(0.0, 1.0)
}

#[must_use]
pub fn used_of(used: u64, total: u64) -> Label {
    let (used, total) = (format_bytes(used), format_bytes(total));
    tr!(
        "shell.vitals.of",
        used = used.as_str(),
        total = total.as_str()
    )
}

#[must_use]
pub fn celsius(degrees: f32) -> String {
    format!("{degrees:.0}°C")
}

#[must_use]
pub fn rate(per_second: f32) -> String {
    format!("{}/s", format_bytes(per_second.max(0.0) as u64))
}

#[must_use]
pub fn brief_rate(per_second: f32) -> String {
    let mut value = per_second.max(0.0);
    let mut unit = 0;
    while value >= KIBI && unit + 1 < UNITS.len() {
        value /= KIBI;
        unit += 1;
    }
    match value < 10.0 && unit > 0 {
        true => format!("{value:.1}{}", UNITS[unit]),
        false => format!("{value:.0}{}", UNITS[unit]),
    }
}

#[must_use]
pub fn uptime(up: Duration) -> Label {
    let minutes = up.as_secs() / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match days {
        0 => tr!("shell.vitals.up-hours", hours = hours, minutes = minutes),
        _ => tr!("shell.vitals.up-days", days = days, hours = hours),
    }
}
