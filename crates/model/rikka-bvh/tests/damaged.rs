use rikka_test_property::Property;

use crate::support::{data, read, world};

#[test]
fn damaged_motions_never_panic() {
    let original = String::from_utf8(data("walk.bvh")).unwrap();
    Property::new().cases(512).check(
        |source| source.damage_text(&original),
        |damaged| {
            if let Ok(model) = read(damaged.0) {
                world(&model, 0.1);
            }
        },
    );
}
