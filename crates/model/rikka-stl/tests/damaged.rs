use rikka_model_core::Import;
use rikka_test_property::Property;

use crate::support::registry;

const BINARY: &[u8] = include_bytes!("../assets/teapot.stl");
const TEXT: &str = include_str!("../assets/cubes.stl");

#[test]
fn damaged_files_never_panic() {
    Property::new().cases(512).check(
        |source| match source.below(3) {
            0 => source.damage(BINARY),
            _ => source.damage_text(TEXT),
        },
        |damaged| {
            let _ = Import::named_bytes("damaged.stl", damaged.0, registry()).run();
        },
    );
}
