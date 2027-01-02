use rikka_nt_motion::keyframes::{Course, Keyframe, Stand, value};
use rikka_nt_motion::{Kind, Quantity};

use crate::{assert_near, words};

const LINEAR: u32 = 0;
const BEZIER: u32 = 1;
const STEPS: u32 = 2;
const BACK: u32 = 0x1_0001;
const BOUNCE: u32 = 0x1_0002;
const CIRCLE: u32 = 0x1_0003;
const ELASTIC: u32 = 0x1_0004;
const EXPONENTIAL: u32 = 0x1_0005;
const POWER: u32 = 0x1_0006;
const SINE: u32 = 0x1_0007;

const FORWARD: i64 = 0;
const BACKWARD: i64 = 1;
const THERE_AND_BACK: i64 = 2;

fn keyframe(time: f32, easing: (u32, [f32; 4]), goal: f32) -> Vec<u8> {
    const CONSTANT: u32 = 1;
    let (kind, parameters) = easing;
    let [first, second, third, fourth] = parameters.map(f32::to_bits);
    words(&[
        time.to_bits(),
        kind,
        first,
        second,
        third,
        fourth,
        CONSTANT,
        0,
        goal.to_bits(),
        0,
        0,
        0,
    ])
}

fn from_zero_to_one(easing: (u32, [f32; 4])) -> Vec<Keyframe> {
    let start = keyframe(0.0, (LINEAR, [0.0; 4]), 0.0);
    let end = keyframe(1.0, easing, 1.0);
    Keyframe::read_all(Kind::Scalar, &[start, end].concat())
}

fn number_at(keyframes: &[Keyframe], course: &Course, time: f32) -> Option<(f32, bool)> {
    let start = Quantity::scalar(-1.0);
    match value(keyframes, course, time, start, false, |_| None)? {
        Stand::Waiting => None,
        Stand::Running(value) => Some((value.parts()[0], false)),
        Stand::Over(value) => Some((value.parts()[0], true)),
    }
}

#[test]
fn truths_are_told_as_numbers() {
    let hidden = keyframe(0.0, (LINEAR, [0.0; 4]), 0.0);
    let seen = keyframe(1.0, (LINEAR, [0.0; 4]), 1.0);
    let keyframes = Keyframe::read_all(Kind::Boolean, &[hidden, seen].concat());
    let once = Course::new(0.0, 1.0, FORWARD, false);
    assert_eq!(number_at(&keyframes, &once, 0.5), Some((0.0, false)));
    assert_eq!(number_at(&keyframes, &once, 1.0), Some((1.0, true)));
}

#[test]
fn easings_lead_from_start_to_end_by_their_curves() {
    let cases = [
        (LINEAR, [0.0; 4], 0.25, 0.25),
        (BEZIER, [0.42, 0.0, 0.58, 1.0], 0.5, 0.5),
        (BEZIER, [0.0, 0.0, 0.58, 1.0], 0.5, 0.6846),
        (STEPS, [4.0, 0.0, 4.0, 0.0], 0.55, 0.5),
        (CIRCLE, [0.0; 4], 0.6, 0.2),
        (EXPONENTIAL, [0.0, 2.0, 0.0, 0.0], 0.5, 0.2689),
        (POWER, [0.0, 3.0, 0.0, 0.0], 0.5, 0.125),
        (POWER, [1.0, 3.0, 0.0, 0.0], 0.5, 0.875),
        (POWER, [2.0, 3.0, 0.0, 0.0], 0.25, 0.0625),
        (SINE, [0.0; 4], 0.5, 0.2929),
        (BACK, [0.0, 1.0, 0.0, 0.0], 0.5, -0.375),
    ];
    let once = Course::new(0.0, 1.0, FORWARD, false);
    for (kind, parameters, time, expected) in cases {
        let keyframes = from_zero_to_one((kind, parameters));
        let (value, is_over) = number_at(&keyframes, &once, time).unwrap();
        assert_near(value, expected);
        assert!(!is_over);
    }
    for (kind, second, third) in [(BOUNCE, 3.0, 2.0), (ELASTIC, 3.0, 3.0), (BACK, 1.0, 0.0)] {
        let keyframes = from_zero_to_one((kind, [1.0, second, third, 0.0]));
        assert_near(number_at(&keyframes, &once, 0.0).unwrap().0, 0.0);
        let (end, is_over) = number_at(&keyframes, &once, 1.0).unwrap();
        assert_near(end, 1.0);
        assert!(is_over);
    }
}

#[test]
fn runs_as_often_and_in_the_direction_asked_for() {
    let keyframes = from_zero_to_one((LINEAR, [0.0; 4]));
    let cases = [
        (Course::new(0.0, 1.0, BACKWARD, false), 0.25, 0.75, false),
        (Course::new(0.0, 2.0, FORWARD, false), 1.25, 0.25, false),
        (
            Course::new(0.0, 2.0, THERE_AND_BACK, false),
            1.25,
            0.75,
            false,
        ),
        (Course::new(0.0, 2.0, THERE_AND_BACK, false), 5.0, 0.0, true),
        (Course::new(0.0, 1.5, FORWARD, false), 5.0, 0.5, true),
        (Course::new(0.0, -1.0, FORWARD, false), 1000.5, 0.5, false),
        (Course::new(2.0, 1.0, FORWARD, true), 1.0, 0.0, false),
    ];
    for (course, time, expected, ends) in cases {
        let (value, is_over) = number_at(&keyframes, &course, time).unwrap();
        assert_near(value, expected);
        assert_eq!(is_over, ends, "{course:?}");
    }
    let late = Course::new(2.0, 1.0, FORWARD, false);
    assert_eq!(number_at(&keyframes, &late, 1.0), None);
}

#[test]
fn begins_at_the_value_from_before_without_a_first_keyframe() {
    let end = keyframe(2.0, (LINEAR, [0.0; 4]), 3.0);
    let keyframes = Keyframe::read_all(Kind::Scalar, &end);
    let once = Course::new(0.0, 1.0, FORWARD, false);
    assert_near(number_at(&keyframes, &once, 1.0).unwrap().0, 1.0);
}

#[test]
fn turns_the_shorter_way_and_mixes_colors_by_hue() {
    let still = [0.0, 0.0, 0.0, 1.0];
    let half = std::f32::consts::FRAC_PI_4;
    let quarter_turn = [0.0, 0.0, -half.sin(), -half.cos()];
    let from = Quantity::new(Kind::Quaternion, &still);
    let to = Quantity::new(Kind::Quaternion, &quarter_turn);
    let middle = from.mixed(&to, 0.5);
    assert_near(middle.parts()[2], (half / 2.0).sin());
    assert_near(middle.parts()[3], (half / 2.0).cos());

    let red = Quantity::new(Kind::Color, &[1.0, 0.0, 0.0, 1.0]);
    let blue = Quantity::new(Kind::Color, &[0.0, 0.0, 1.0, 1.0]);
    let between = red.mixed_by_hue(&blue, 0.5);
    for (found, expected) in between.parts().iter().zip([1.0, 0.0, 1.0, 1.0]) {
        assert_near(*found, expected);
    }
}
