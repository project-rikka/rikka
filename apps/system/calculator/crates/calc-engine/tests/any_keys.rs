use calc_engine::{Engine, Key, Operator, Unary};
use rikka_test_property::{Property, Source};

const LONGEST: usize = 40;

fn key(source: &mut Source) -> Key {
    match source.below(12) {
        0..=4 => Key::Digit(source.int(0..=9)),
        5 => Key::Point,
        6 | 7 => Key::Operator(source.pick(&[
            Operator::Add,
            Operator::Subtract,
            Operator::Multiply,
            Operator::Divide,
        ])),
        8 => Key::Unary(source.pick(&[
            Unary::Reciprocal,
            Unary::Square,
            Unary::SquareRoot,
            Unary::Negate,
        ])),
        9 => source.pick(&[Key::Percent, Key::Backspace]),
        10 => source.pick(&[Key::Clear, Key::ClearEntry]),
        _ => Key::Equals,
    }
}

#[test]
fn any_keys_leave_a_readable_display() {
    Property::new().cases(4096).check(
        |source| source.vec(1..=60, key),
        |keys| {
            let mut engine = Engine::default();
            for key in keys {
                engine.press(key);
                let shown = engine.display();
                assert!(
                    !shown.is_empty() && shown.chars().count() <= LONGEST,
                    "{shown}"
                );
                assert!(!shown.contains("NaN") && !shown.contains("inf"), "{shown}");
                let _ = engine.expression();
            }
        },
    );
}
