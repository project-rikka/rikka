use animator_fluid::{Emitter, EmitterId, EmitterLevels, Pour, Shape};

fn blob() -> Emitter {
    Emitter::new(EmitterId(1), "palm", Shape::blob())
}

fn partitioned(emitter: &Emitter, seed: u64, end: f32) -> Vec<u32> {
    let mut state = seed;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut landings = Vec::new();
    let mut after = f32::NEG_INFINITY;
    let mut through = 0.0;
    while after < end {
        if emitter.lands_between(after, through) {
            landings.push(emitter.pour.start());
        }
        after = through;
        through += match next() {
            step if step < 0.2 => 1.0,
            step if step < 0.4 => step * 0.5,
            step => step * 9.0,
        };
    }
    landings
}

#[test]
fn stream_pours_for_its_span() {
    let mut hose = Emitter::new(EmitterId(4), "hose", Shape::Stream);
    hose.pour = Pour::from_start(30).lasting_seconds(1.5);
    assert_eq!(hose.pour.length(), 45);
    for (frame, on) in [(29.9, false), (30.0, true), (74.9, true), (75.0, false)] {
        assert_eq!(hose.sample(frame).on, on, "{frame}");
    }
    assert_eq!(hose.last_frame(), 75);
    let litres = hose.litres();
    assert!(
        (litres - EmitterLevels::default().rate * 1.5).abs() < 1e-4,
        "{litres}"
    );
    assert_eq!(hose.pour.starting_at(60), Pour::new(60, 15));
    assert_eq!(hose.pour.starting_at(200), Pour::new(74, 1));
    assert_eq!(hose.pour.ending_at(10), Pour::new(30, 1));
}

#[test]
fn blob_lands_once_at_start() {
    for start in [0, 12, 81] {
        let mut emitter = blob();
        emitter.pour = Pour::from_start(start);
        for seed in 0..64 {
            assert_eq!(partitioned(&emitter, seed, 200.0), [start], "{seed}");
        }
        assert_eq!(emitter.last_frame(), start);
    }
    let mut emitter = blob();
    emitter.pour = Pour::from_start(40);
    assert!(emitter.lands_between(12.0, 40.0));
    assert!(!emitter.lands_between(40.0, 80.9));
    assert!(!emitter.sample(39.0).on && emitter.sample(41.0).on);
    let stream = Emitter::new(EmitterId(2), "hose", Shape::Stream);
    assert!(!stream.lands_between(f32::NEG_INFINITY, 1e6));
}
