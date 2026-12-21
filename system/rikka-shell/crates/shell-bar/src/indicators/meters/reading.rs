use rikka_format::percent;
use rikka_sysmon::Vitals;
use rikka_types::Color;
use rikka_ui::palette;
use shell_feeds::vitals::{brief_rate, celsius, heat};

use crate::indicators::meters::Meter;

const USAGE: Limits = Limits {
    strained: 0.8,
    critical: 0.95,
};

const MEMORY: Limits = Limits {
    strained: 0.8,
    critical: 0.92,
};

const FULLNESS: Limits = Limits {
    strained: 0.85,
    critical: 0.95,
};

const HEAT: Limits = Limits {
    strained: 0.8,
    critical: 0.95,
};

#[derive(Clone, Copy)]
struct Limits {
    strained: f32,
    critical: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Calm,
    Strained,
    Critical,
}

impl Tone {
    fn of(level: f32, limits: Limits) -> Tone {
        match level {
            level if level >= limits.critical => Tone::Critical,
            level if level >= limits.strained => Tone::Strained,
            _ => Tone::Calm,
        }
    }

    #[must_use]
    pub(super) fn color(self) -> Color {
        let palette = palette();
        match self {
            Tone::Calm => palette.accent,
            Tone::Strained => palette.warning,
            Tone::Critical => palette.danger,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Reading {
    Level {
        level: f32,
        value: String,
        tone: Tone,
    },
    Rates {
        receive: String,
        send: String,
    },
}

impl Reading {
    #[must_use]
    pub(super) fn tone(&self) -> Tone {
        match self {
            Reading::Level { tone, .. } => *tone,
            Reading::Rates { .. } => Tone::Calm,
        }
    }
}

#[must_use]
pub(super) fn fullness(level: f32) -> Tone {
    Tone::of(level, FULLNESS)
}

#[must_use]
pub(super) fn read(meter: Meter, vitals: &Vitals) -> Option<Reading> {
    let level = |level: f32, limits: Limits| Reading::Level {
        level,
        value: percent(level),
        tone: Tone::of(level, limits),
    };
    Some(match meter {
        Meter::Cpu => level(vitals.cpu.usage, USAGE),
        Meter::Memory => level(vitals.memory.fraction(), MEMORY),
        Meter::Gpu => level(vitals.main_gpu()?.usage, USAGE),
        Meter::Temperature => {
            let degrees = vitals.cpu_temperature()?;
            let level = heat(degrees);
            Reading::Level {
                level,
                value: celsius(degrees),
                tone: Tone::of(level, HEAT),
            }
        }
        Meter::Disk => level(vitals.system_volume()?.fraction(), FULLNESS),
        Meter::Network => {
            let traffic = vitals.traffic();
            Reading::Rates {
                receive: brief_rate(traffic.receive),
                send: brief_rate(traffic.send),
            }
        }
    })
}
