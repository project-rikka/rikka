use rikka_color_lookup::ColorLookup;
use rikka_test_property::Property;

const CUBE: &str = "TITLE \"swap\"
LUT_3D_SIZE 2
DOMAIN_MIN 0 0 -0.5
DOMAIN_MAX 1 2 1
0.0 0 0
0.0 0 1
0.0 1 0
0.0 1 1
1.0 0 0
1.0 0 1
1.0 1 0
1.0 1 1
";

#[test]
fn damaged_tables_never_panic() {
    Property::new().cases(1024).check(
        |source| source.damage_text(CUBE).into_text(),
        |text| {
            let _ = ColorLookup::parse(&text);
        },
    );
}
