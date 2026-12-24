use rikka_test_property::Property;
use youtube_stream::{Captions, Master};

use crate::captions::AUTOMATIC;
use crate::master::RECORDED;

#[test]
fn damaged_manifests_never_panic() {
    let original = std::fs::read_to_string(RECORDED).expect("the recorded manifest is readable");
    Property::new().cases(512).check(
        |source| source.damage_text(&original).into_text(),
        |text| {
            let _ = Master::parse(&text).tiers();
        },
    );
}

#[test]
fn damaged_captions_never_panic() {
    Property::new().cases(2048).check(
        |source| source.damage_text(AUTOMATIC).into_text(),
        |text| {
            let _ = Captions::parse(&text);
        },
    );
}
