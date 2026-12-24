use rikka_nix_log::Decoder;
use rikka_test_property::Property;

const BUILD: &str = include_str!("fixtures/build.jsonl");

#[test]
fn damaged_logs_never_panic() {
    let lines: Vec<&str> = BUILD.lines().collect();
    Property::new().cases(256).check(
        |source| {
            source.vec(1..=64, |source| {
                let line = source.pick(&lines);
                match source.bool() {
                    true => source.mutate_numbers(line),
                    false => line.to_owned(),
                }
            })
        },
        |lines| {
            let mut decoder = Decoder::new();
            for line in &lines {
                let _ = decoder.decode(line);
                let _ = decoder.tally();
            }
        },
    );
}
