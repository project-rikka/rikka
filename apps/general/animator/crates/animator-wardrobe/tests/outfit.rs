use animator_track::Tracks;
use animator_wardrobe::{Outfit, ShownKey, Wardrobe};
use rikka_model_core::{Material, MaterialId, Model};

pub(crate) fn key(material: &str, frame: u32, shown: bool) -> ShownKey {
    ShownKey {
        material: material.to_owned(),
        frame,
        shown,
    }
}

fn keyed(keys: impl IntoIterator<Item = ShownKey>) -> Outfit {
    let keys: Tracks<ShownKey> = keys.into_iter().collect();
    Outfit::new(keys, Default::default(), Default::default())
}

#[test]
fn keys_hold_until_the_next_and_rest_before_the_first() {
    let mut outfit = keyed([key("上着", 10, false), key("上着", 40, true)]);
    let cases = [
        (0.0, true),
        (9.5, true),
        (9.9995, false),
        (10.0, false),
        (39.9, false),
        (40.0, true),
        (900.0, true),
    ];
    for (frame, shown) in cases {
        assert_eq!(outfit.is_shown("上着", frame), shown, "frame {frame}");
    }
    outfit.rest("上着", false);
    assert!(!outfit.is_shown("上着", 5.0));
    assert!(outfit.is_shown("上着", 45.0));
}

#[test]
fn resting_state_shows_unkeyed_materials() {
    let mut outfit = Outfit::default();
    assert!(outfit.is_empty());
    outfit.rest("靴", false);
    assert!(!outfit.is_shown("靴", 120.0));
    assert!(outfit.is_shown("肌", 120.0));
    assert!(!outfit.is_empty());
    outfit.rest("靴", true);
    assert!(outfit.is_empty());
}

#[test]
fn absent_materials_stay_hidden_for_the_whole_take() {
    let mut outfit = keyed([
        key("上着", 0, false),
        key("上着", 30, false),
        key("スカート", 10, false),
        key("靴", 0, false),
        key("靴", 50, true),
    ]);
    outfit.rest("帽子", false);
    outfit.rest("リボン", false);
    outfit.keys.insert(key("リボン", 60, true));
    let absent: Vec<&str> = outfit.absent().collect();
    assert_eq!(absent, ["上着", "帽子"]);
}

#[test]
fn dressing_keeps_rest_and_slots_but_not_keys() {
    let mut outfit = keyed([key("上着", 10, false)]);
    outfit.rest("靴", false);
    outfit.assign("靴", Some(rikka_model_core::PartSlot::Accessories));
    let dressing = outfit.dressing();
    assert!(dressing.keys.is_empty());
    assert!(!dressing.rests_shown("靴"));
    assert_eq!(
        dressing.assigned("靴"),
        Some(rikka_model_core::PartSlot::Accessories)
    );
}

#[test]
fn taken_off_garment_is_worn_until_the_frame_and_gone_after() {
    let figure = Model {
        materials: ["肌", "シャツ", "スカート"]
            .into_iter()
            .map(Material::new)
            .collect(),
        ..Model::default()
    };
    let wardrobe = Wardrobe::from_model(&figure);
    let skirt = ["スカート".to_owned()];
    let mut outfit = Outfit::default();
    for key in ShownKey::for_materials(&skirt, 30, |_| false) {
        assert!(outfit.keys.insert(key).is_none());
    }
    assert!(outfit.is_shown("スカート", 29.0));
    assert!(!outfit.is_shown("スカート", 30.0));
    assert!(!outfit.is_shown("スカート", 300.0));
    assert!(outfit.is_shown("シャツ", 30.0));
    let mut hidden = Vec::new();
    wardrobe.hidden_at(&outfit, 45.0, &mut hidden);
    assert_eq!(hidden, [MaterialId(2)]);
    assert!(
        wardrobe.absent(&outfit).is_empty(),
        "it is still worn before the frame"
    );
    let mut from_start = Outfit::default();
    for key in ShownKey::for_materials(&skirt, 0, |_| false) {
        assert!(from_start.keys.insert(key).is_none());
    }
    assert_eq!(wardrobe.absent(&from_start), [MaterialId(2)]);
}
