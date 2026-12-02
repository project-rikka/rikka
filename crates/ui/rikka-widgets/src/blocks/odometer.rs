use rikka_ui::{View, motion};

use crate::blocks::flex::{Flex, row_of};

#[derive(Hash)]
enum Place<'a> {
    Digit {
        run: usize,
        from_end: usize,
        digit: char,
    },
    Text {
        run: usize,
        text: &'a str,
    },
}

pub fn odometer<V: View>(value: &str, piece: impl Fn(String) -> V) -> Flex {
    let mut pieces = Vec::new();
    for (run, text) in runs(value).enumerate() {
        if text.starts_with(char::is_numeric) {
            let digits = text.chars().count();
            for (at, digit) in text.chars().enumerate() {
                let place = Place::Digit {
                    run,
                    from_end: digits - at,
                    digit,
                };
                pieces.push(motion::roll(place, piece(digit.to_string())));
            }
        } else {
            pieces.push(motion::roll(
                Place::Text { run, text },
                piece(text.to_owned()),
            ));
        }
    }
    row_of(pieces)
}

fn runs(value: &str) -> impl Iterator<Item = &str> {
    let mut rest = value;
    std::iter::from_fn(move || {
        let numeric = rest.chars().next()?.is_numeric();
        let end = rest
            .find(|character: char| character.is_numeric() != numeric)
            .unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        Some(run)
    })
}
