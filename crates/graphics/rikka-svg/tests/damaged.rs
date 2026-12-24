use rikka_svg::Svg;
use rikka_test_property::Property;

const FIXTURES: &str = "tests/fixtures";
const SIDE: u32 = 48;

fn fixtures() -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir(FIXTURES)
        .expect("fixtures folder")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "svg"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("a readable fixture"))
        .collect()
}

#[test]
fn damaged_documents_never_panic() {
    let fixtures = fixtures();
    Property::new().cases(512).check(
        |source| {
            let whole = &fixtures[source.below(fixtures.len())];
            source.damage_text(whole)
        },
        |damaged| {
            if let Ok(document) = Svg::from_bytes(&damaged.0) {
                let _ = document.render(SIDE, SIDE);
            }
        },
    );
}
