use rikka_model_core::PartSlot;

#[test]
fn material_names_guess_their_slot() {
    let cases: &[(&str, PartSlot)] = &[
        ("シャツ", PartSlot::Top),
        ("ブラウス", PartSlot::Top),
        ("上着", PartSlot::Top),
        ("制服リボン", PartSlot::Top),
        ("体操服", PartSlot::Top),
        ("服", PartSlot::Top),
        ("Jacket", PartSlot::Top),
        ("tops_01", PartSlot::Top),
        ("N00_002_01_Tops_01_CLOTH (Instance)", PartSlot::Top),
        ("N00_010_01_Onepiece_00_CLOTH", PartSlot::Top),
        ("BodySuit", PartSlot::Top),
        ("スカート", PartSlot::Bottom),
        ("スカートリボン", PartSlot::Bottom),
        ("ショートパンツ", PartSlot::Bottom),
        ("skirt_frill", PartSlot::Bottom),
        ("N00_001_02_Bottoms_01_CLOTH (Instance)", PartSlot::Bottom),
        ("ブラ", PartSlot::InnerTop),
        ("ブラジャー", PartSlot::InnerTop),
        ("下着上", PartSlot::InnerTop),
        ("Bra", PartSlot::InnerTop),
        ("パンツ", PartSlot::InnerBottom),
        ("下着", PartSlot::InnerBottom),
        ("Panties", PartSlot::InnerBottom),
        ("手袋", PartSlot::Gloves),
        ("Gloves_L", PartSlot::Gloves),
        ("靴下", PartSlot::Legwear),
        ("ニーソックス", PartSlot::Legwear),
        ("Stockings", PartSlot::Legwear),
        ("ｓｏｃｋｓ", PartSlot::Legwear),
        ("靴", PartSlot::Shoes),
        ("ブーツ", PartSlot::Shoes),
        ("N00_007_03_Shoes_01_CLOTH", PartSlot::Shoes),
        ("ShoeSole", PartSlot::Shoes),
        ("髪飾り", PartSlot::Accessories),
        ("ヘアピン", PartSlot::Accessories),
        ("ブラックリボン", PartSlot::Accessories),
        ("Necklace", PartSlot::Accessories),
        ("acc_hat", PartSlot::Accessories),
        ("肌", PartSlot::Body),
        ("顔", PartSlot::Face),
        ("髪", PartSlot::Hair),
        ("白目", PartSlot::Face),
        ("N00_000_00_Body_00_SKIN (Instance)", PartSlot::Body),
        ("N00_000_00_FaceMouth_00_FACE (Instance)", PartSlot::Face),
        ("N00_000_Hair_00_HAIR (Instance)", PartSlot::Hair),
        ("EyeHighlight", PartSlot::Face),
        ("mat_07", PartSlot::Other),
        ("", PartSlot::Other),
        ("String", PartSlot::Other),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(name, expected)| {
            let guessed = PartSlot::guess([*name]);
            (guessed != *expected).then(|| format!("{name}: {guessed:?}, expected {expected:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn an_english_alias_guesses_when_the_name_does_not() {
    assert_eq!(PartSlot::guess(["材質3", "skirt"]), PartSlot::Bottom);
    assert_eq!(PartSlot::guess(["靴", "hair"]), PartSlot::Shoes);
}

#[test]
fn slot_ids_round_trip() {
    for slot in PartSlot::ALL {
        assert_eq!(PartSlot::from_id(slot.id()), Some(slot));
    }
}
