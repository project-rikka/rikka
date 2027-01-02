use rikka_nt_counters::{Counter, Instance, Meter, Reading, Times};

const SECOND: u64 = 10_000_000;

fn counter(instance: &Instance, number: u8) -> u64 {
    let found = instance.counters.iter().find(|(known, _)| *known == number);
    match found.expect("the counter is there").1 {
        Counter::Half(value) => value.into(),
        Counter::Word(value) => value,
    }
}

fn reading(busy: u64, idle: u64, frequency: u32) -> Reading {
    Reading {
        times: Times {
            user: busy,
            idle,
            ..Times::default()
        },
        frequency,
        nominal: 2000,
    }
}

#[test]
fn reads_times_of_linux() {
    let line = "cpu12 5 3 7 100 20 2 1 0 0 0";
    let times = Times {
        idle: 12_000_000,
        user: 800_000,
        background: 300_000,
        privileged: 1_000_000,
        interrupt: 200_000,
        deferred: 100_000,
    };
    assert_eq!(Times::read(line), Some((12, times)));
    assert_eq!(Times::read("cpu  5 3 7 100 20 2 1 0 0 0"), None);
    assert_eq!(Times::read("intr 1 2 3"), None);
}

#[test]
fn utility_follows_speed() {
    const UTILITY: u8 = 26;
    const ELAPSED: u8 = 27;
    const CYCLES: u8 = 33;
    const BUSY: u8 = 34;
    let mut meter = Meter::default();
    let before = meter.follow(&[reading(0, 0, 2000), reading(0, 0, 2000)]);
    let half_fast = reading(SECOND / 2, SECOND / 2, 3000);
    let whole_slow = reading(SECOND, 0, 1000);
    let after = meter.follow(&[half_fast, whole_slow]);
    let gone =
        |index: usize, number: u8| counter(&after[index], number) - counter(&before[index], number);
    let cases = [("0,0", 75, 3000), ("0,1", 50, 1000)];
    for (index, (name, utility, frequency)) in cases.into_iter().enumerate() {
        assert_eq!(after[index].name, name);
        assert_eq!(gone(index, UTILITY) / gone(index, ELAPSED), utility);
        assert_eq!(gone(index, CYCLES) / gone(index, BUSY), frequency);
    }
    for (index, name) in [(2, "0,_Total"), (3, "_Total")] {
        assert_eq!(after[index].name, name);
        assert_eq!(gone(index, UTILITY) * 2 / gone(index, ELAPSED), 125);
    }
}

#[test]
fn utility_never_falls_when_speed_does() {
    const UTILITY: u8 = 26;
    let mut meter = Meter::default();
    let fast = meter.follow(&[reading(SECOND, SECOND, 4000)]);
    let slow = meter.follow(&[reading(SECOND, 2 * SECOND, 500)]);
    assert_eq!(counter(&fast[0], UTILITY), counter(&slow[0], UTILITY));
}
