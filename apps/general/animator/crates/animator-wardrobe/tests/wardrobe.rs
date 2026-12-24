use animator_wardrobe::{Outfit, Wardrobe};
use rikka_model_core::PartSlot;
use rikka_model_core::{Material, MaterialId, Model};

use crate::outfit::key;

fn model(names: &[&str]) -> Model {
    Model {
        materials: names.iter().map(|name| Material::new(*name)).collect(),
        ..Model::default()
    }
}

#[test]
fn materials_group_into_parts_the_outfit_can_reassign() {
    let wardrobe = Wardrobe::from_model(&model(&["肌", "シャツ", "スカート", "靴", "シャツ", ""]));
    let names: Vec<&str> = wardrobe
        .garments()
        .iter()
        .map(|garment| garment.name.as_str())
        .collect();
    assert_eq!(names, ["肌", "シャツ", "スカート", "靴", "#5"]);
    assert_eq!(
        wardrobe
            .garment("シャツ")
            .map(|garment| garment.materials.clone()),
        Some(vec![MaterialId(1), MaterialId(4)])
    );
    let mut outfit = Outfit::default();
    let slots = |outfit: &Outfit| -> Vec<PartSlot> {
        wardrobe
            .parts(outfit)
            .iter()
            .map(|part| part.slot)
            .collect()
    };
    assert_eq!(
        slots(&outfit),
        [
            PartSlot::Top,
            PartSlot::Bottom,
            PartSlot::Shoes,
            PartSlot::Body,
            PartSlot::Other
        ]
    );
    outfit.assign("靴", Some(PartSlot::Accessories));
    outfit.assign("#5", Some(PartSlot::Shoes));
    assert_eq!(wardrobe.names_in(&outfit, PartSlot::Accessories), ["靴"]);
    assert_eq!(wardrobe.names_in(&outfit, PartSlot::Shoes), ["#5"]);
    assert_eq!(
        slots(&outfit),
        [
            PartSlot::Top,
            PartSlot::Bottom,
            PartSlot::Shoes,
            PartSlot::Accessories,
            PartSlot::Body
        ]
    );
}

#[test]
fn hidden_materials_follow_the_outfit_at_each_frame() {
    let wardrobe = Wardrobe::from_model(&model(&["肌", "シャツ", "スカート", "シャツ"]));
    let mut outfit = Outfit::default();
    outfit.rest("スカート", false);
    outfit.keys.insert(key("シャツ", 20, false));
    let mut hidden = Vec::new();
    wardrobe.hidden_at(&outfit, 10.0, &mut hidden);
    assert_eq!(hidden, [MaterialId(2)]);
    wardrobe.hidden_at(&outfit, 20.0, &mut hidden);
    assert_eq!(hidden, [MaterialId(1), MaterialId(3), MaterialId(2)]);
    assert_eq!(wardrobe.absent(&outfit), [MaterialId(2)]);
}
