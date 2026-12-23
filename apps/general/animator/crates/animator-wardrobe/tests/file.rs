use animator_wardrobe::{Error, Outfit, OutfitFile};
use rikka_model_core::PartSlot;
use serde_json::json;

use crate::outfit::key;

fn dressed() -> Outfit {
    let mut outfit = Outfit::default();
    outfit.keys.insert(key("上着", 10, false));
    outfit.keys.insert(key("上着", 40, true));
    outfit.keys.insert(key("靴", 0, false));
    outfit.rest("帽子", false);
    outfit.assign("スカートリボン", Some(PartSlot::Accessories));
    outfit
}

#[test]
fn outfits_round_trip_through_their_file() {
    let outfit = dressed();
    let json = serde_json::to_value(OutfitFile::from_outfit(&outfit)).expect("outfit encodes");
    assert_eq!(json["slots"]["スカートリボン"], json!("accessories"));
    assert_eq!(json["hidden"], json!(["帽子"]));
    let file: OutfitFile = serde_json::from_value(json).expect("outfit decodes");
    assert_eq!(file.outfit().expect("outfit is valid"), outfit);
}

#[test]
fn an_empty_outfit_writes_nothing() {
    let file = OutfitFile::from_outfit(&Outfit::default());
    assert!(file.is_empty());
    assert_eq!(serde_json::to_value(file).expect("encodes"), json!({}));
}

#[test]
fn outfit_files_refuse_repeats_and_unnamed_materials() {
    let repeated: OutfitFile = serde_json::from_value(json!({
        "keys": [
            {"material": "靴", "frame": 3, "shown": false},
            {"material": "靴", "frame": 3, "shown": true},
        ]
    }))
    .expect("decodes");
    assert!(matches!(
        repeated.outfit(),
        Err(Error::Repeated { frame: 3, .. })
    ));
    let unnamed: OutfitFile = serde_json::from_value(json!({"hidden": [" "]})).expect("decodes");
    assert!(matches!(unnamed.outfit(), Err(Error::Unnamed)));
    let unknown = serde_json::from_value::<OutfitFile>(json!({"slots": {"靴": "hat"}}));
    assert!(unknown.is_err());
}
