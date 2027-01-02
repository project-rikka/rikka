use crate::query::{Counter, Instance};

/// The name of the set that counts what processors do.
pub const PROCESSORS: &str = "Processor Information";

/// What one processor did since the system started, in ticks of 100 ns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    pub idle: u64,
    pub user: u64,
    /// The part of `user` that gives way to everything else.
    pub background: u64,
    /// Includes `interrupt` and `deferred`.
    pub privileged: u64,
    pub interrupt: u64,
    pub deferred: u64,
}

/// What one processor did, and how fast it runs now, in megahertz.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub times: Times,
    pub frequency: u32,
    pub nominal: u32,
}

/// Sums up how much work processors did, for which the time they were busy
/// counts more the faster they ran.
#[derive(Debug, Default)]
pub struct Meter {
    works: Vec<Work>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Work {
    seen: Reading,
    utility: u64,
    privileged: u64,
    cycles: u64,
}

#[derive(Clone, Copy)]
enum Width {
    Half,
    Word,
}

type Count = (u8, Width, u64);

const COUNTS: usize = 20;

impl Times {
    /// Reads what `/proc/stat` says about one processor, with its number.
    pub fn read(line: &str) -> Option<(u32, Self)> {
        const TICKS_PER_JIFFY: u64 = 100_000;
        const FIELDS: usize = 7;
        let mut words = line.split_whitespace();
        let number = words.next()?.strip_prefix("cpu")?.parse().ok()?;
        let mut ticks = [0; FIELDS];
        for (ticks, word) in ticks.iter_mut().zip(words) {
            *ticks = word.parse::<u64>().ok()? * TICKS_PER_JIFFY;
        }
        let [user, nice, system, idle, waiting, interrupt, deferred] = ticks;
        let times = Self {
            idle: idle + waiting,
            user: user + nice,
            background: nice,
            privileged: system + interrupt + deferred,
            interrupt,
            deferred,
        };
        Some((number, times))
    }

    pub fn busy(&self) -> u64 {
        self.user + self.privileged
    }

    pub fn elapsed(&self) -> u64 {
        self.idle + self.busy()
    }
}

impl Reading {
    fn percent(&self) -> u64 {
        u64::from(self.frequency) * 100 / u64::from(self.nominal.max(1))
    }
}

impl Work {
    fn follow(&mut self, reading: Reading) {
        let (now, before) = (reading.times, self.seen.times);
        let busy = now.busy().saturating_sub(before.busy());
        let privileged = now.privileged.saturating_sub(before.privileged);
        self.utility += busy * reading.percent();
        self.privileged += privileged * reading.percent();
        self.cycles += busy * u64::from(reading.frequency);
        self.seen = reading;
    }

    fn counts(&self) -> [Count; COUNTS] {
        use Width::{Half, Word};
        const TICKS_PER_BEAT: u64 = 1000;
        const NO_LIMIT: u64 = 100;
        let Reading {
            times, frequency, ..
        } = self.seen;
        let busy = times.busy() / TICKS_PER_BEAT;
        let elapsed = times.elapsed() / TICKS_PER_BEAT;
        let utility = self.utility / TICKS_PER_BEAT;
        [
            (0, Word, times.idle),
            (1, Word, times.user),
            (2, Word, times.privileged),
            (4, Word, times.deferred),
            (5, Word, times.interrupt),
            (8, Word, times.idle),
            (15, Word, times.idle + times.background),
            (16, Half, 0),
            (17, Half, frequency.into()),
            (18, Half, self.seen.percent()),
            (24, Word, utility),
            (25, Half, busy),
            (26, Word, utility),
            (27, Half, elapsed),
            (28, Word, self.privileged / TICKS_PER_BEAT),
            (29, Half, elapsed),
            (30, Half, NO_LIMIT),
            (31, Half, 0),
            (33, Word, self.cycles / TICKS_PER_BEAT),
            (34, Half, busy),
        ]
    }
}

fn mean(all: &[[Count; COUNTS]]) -> Option<[Count; COUNTS]> {
    let mut mean = *all.first()?;
    for (index, (_, _, value)) in mean.iter_mut().enumerate() {
        let sum: u64 = all.iter().map(|counts| counts[index].2).sum();
        *value = sum / all.len() as u64;
    }
    Some(mean)
}

fn instance(name: String, number: u32, counts: [Count; COUNTS]) -> Instance {
    let counters = counts.into_iter().map(|(number, width, value)| {
        let counter = match width {
            Width::Half => Counter::Half(value as u32),
            Width::Word => Counter::Word(value),
        };
        (number, counter)
    });
    Instance {
        name,
        number,
        counters: counters.collect(),
    }
}

impl Meter {
    /// The processors as instances of [`PROCESSORS`], followed by those that
    /// stand for all of them.
    pub fn follow(&mut self, readings: &[Reading]) -> Vec<Instance> {
        const TOTAL: &str = "_Total";
        const MOST_PROCESSORS: u32 = 64;
        self.works.resize(readings.len(), Work::default());
        for (work, reading) in self.works.iter_mut().zip(readings) {
            work.follow(*reading);
        }
        let counts: Vec<_> = self.works.iter().map(Work::counts).collect();
        let mut instances: Vec<_> = (0..)
            .zip(&counts)
            .map(|(number, counts)| instance(format!("0,{number}"), number, *counts))
            .collect();
        if let Some(mean) = mean(&counts) {
            instances.extend([
                instance(format!("0,{TOTAL}"), MOST_PROCESSORS, mean),
                instance(TOTAL.to_owned(), MOST_PROCESSORS + 1, mean),
            ]);
        }
        instances
    }
}
