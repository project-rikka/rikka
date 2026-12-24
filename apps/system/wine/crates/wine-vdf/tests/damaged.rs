use rikka_test_property::Property;
use wine_vdf::parse;

use crate::{COMPATIBILITY_TOOL, TOOL_MANIFEST};

#[test]
fn damaged_files_never_panic() {
    Property::new().cases(4096).check(
        |source| {
            let whole = source.pick(&[COMPATIBILITY_TOOL, TOOL_MANIFEST]);
            source.damage(whole.as_bytes()).into_text()
        },
        |text| {
            let _ = parse(&text);
        },
    );
}
