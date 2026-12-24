use std::time::Duration;

use rikka_animation::{Channel, Curve, Easing, Spring};
use rikka_test_property::{Source, check};

const EASINGS: [Easing; 7] = [
    Easing::Emphasized,
    Easing::EmphasizedDecel,
    Easing::EmphasizedAccel,
    Easing::Standard,
    Easing::StandardDecel,
    Easing::StandardAccel,
    Easing::Linear,
];

const SPRINGS: [Spring; 6] = [
    Spring::FAST_SPATIAL,
    Spring::DEFAULT_SPATIAL,
    Spring::SLOW_SPATIAL,
    Spring::FAST_EFFECTS,
    Spring::DEFAULT_EFFECTS,
    Spring::SLOW_EFFECTS,
];

const FRAME: Duration = Duration::from_micros(16_667);

fn flight(spring: Spring) -> Vec<f32> {
    let mut channel = Channel::new(0.0);
    (0..240)
        .map(|_| {
            spring.step(&mut channel, 1.0, FRAME);
            channel.value
        })
        .collect()
}

#[test]
fn easings_are_monotonic_from_zero_to_one() {
    for easing in EASINGS {
        assert_eq!(easing.transform(0.0), 0.0, "{easing:?}");
        assert_eq!(easing.transform(1.0), 1.0, "{easing:?}");
        assert_eq!(easing.transform(-1.0), 0.0, "{easing:?}");
        assert_eq!(easing.transform(2.0), 1.0, "{easing:?}");
        let mut previous = 0.0;
        for step in 0..=200 {
            let value = easing.transform(step as f32 / 200.0);
            assert!(
                value >= previous - 1e-4,
                "{easing:?} not monotonic at {step}"
            );
            previous = value;
        }
    }
}

#[test]
fn springs_settle_on_target() {
    for spring in SPRINGS {
        let mut channel = Channel::new(0.0);
        spring.step(&mut channel, 1.0, Duration::from_secs(4));
        assert!((channel.value - 1.0).abs() < 1e-3, "{spring:?}");
        assert!(channel.velocity.abs() < 1e-2, "{spring:?}");
    }
}

#[test]
fn spatial_springs_overshoot_effects_springs_do_not() {
    for spring in SPRINGS {
        let peak = flight(spring).into_iter().fold(0.0, f32::max);
        if spring.overshoots() {
            assert!(peak > 1.0, "{spring:?} peaked at {peak}");
        } else {
            assert!(peak <= 1.0 + 1e-4, "{spring:?} peaked at {peak}");
        }
    }
    assert!(Spring::DEFAULT_SPATIAL.overshoots());
    assert!(!Spring::DEFAULT_EFFECTS.overshoots());
}

#[derive(Debug)]
struct Flight {
    spring: Spring,
    from: f32,
    velocity: f32,
    target: f32,
    steps: Vec<Duration>,
}

fn flight_of(source: &mut Source) -> Flight {
    Flight {
        spring: Spring::new(source.float(0.3..=1.5), source.float(50.0..=4000.0)),
        from: source.float(-1000.0..=1000.0),
        velocity: source.float(-5000.0..=5000.0),
        target: source.float(-1000.0..=1000.0),
        steps: source.vec(1..=40, |source| {
            Duration::from_micros(source.int(1..=100_000u64))
        }),
    }
}

#[test]
fn spring_result_does_not_depend_on_how_time_is_split() {
    check(flight_of, |flight| {
        let start = || {
            let mut channel = Channel::new(flight.from);
            channel.velocity = flight.velocity;
            channel
        };
        let mut stepped = start();
        for step in &flight.steps {
            flight.spring.step(&mut stepped, flight.target, *step);
        }
        let mut leapt = start();
        let whole: Duration = flight.steps.iter().sum();
        flight.spring.step(&mut leapt, flight.target, whole);
        let omega = flight.spring.stiffness.sqrt();
        let scale = 1.0_f32
            .max(flight.from.abs())
            .max(flight.target.abs())
            .max(flight.velocity.abs() / omega);
        assert!(
            (stepped.value - leapt.value).abs() <= 2e-3 * scale,
            "stepped to {} but leapt to {}",
            stepped.value,
            leapt.value
        );
        assert!(
            (stepped.velocity - leapt.velocity).abs() <= 2e-3 * scale * omega,
            "stepped at {} but leapt at {}",
            stepped.velocity,
            leapt.velocity
        );
    });
}

#[test]
fn a_target_that_is_no_number_leaves_the_channel_at_rest() {
    for target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut channel = Channel::new(3.0);
        channel.advance(Curve::Spring(Spring::FAST_SPATIAL), target, FRAME);
        assert!(channel.is_resting(), "{target} set it moving");
        assert_eq!(channel.value, 3.0);
        assert!(Channel::new(target).is_resting(), "{target} at the start");
    }
}
