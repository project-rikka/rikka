use animator_wardrobe::Slot;

#[test]
fn material_names_guess_their_slot() {
    let cases: &[(&str, Slot)] = &[
        ("シャツ", Slot::Top),
        ("ブラウス", Slot::Top),
        ("上着", Slot::Top),
        ("制服リボン", Slot::Top),
        ("体操服", Slot::Top),
        ("服", Slot::Top),
        ("Jacket", Slot::Top),
        ("tops_01", Slot::Top),
        ("N00_002_01_Tops_01_CLOTH (Instance)", Slot::Top),
        ("N00_010_01_Onepiece_00_CLOTH", Slot::Top),
        ("BodySuit", Slot::Top),
        ("スカート", Slot::Bottom),
        ("スカートリボン", Slot::Bottom),
        ("ショートパンツ", Slot::Bottom),
        ("skirt_frill", Slot::Bottom),
        ("N00_001_02_Bottoms_01_CLOTH (Instance)", Slot::Bottom),
        ("ブラ", Slot::InnerTop),
        ("ブラジャー", Slot::InnerTop),
        ("下着上", Slot::InnerTop),
        ("Bra", Slot::InnerTop),
        ("パンツ", Slot::InnerBottom),
        ("下着", Slot::InnerBottom),
        ("Panties", Slot::InnerBottom),
        ("手袋", Slot::Gloves),
        ("Gloves_L", Slot::Gloves),
        ("靴下", Slot::Legwear),
        ("ニーソックス", Slot::Legwear),
        ("Stockings", Slot::Legwear),
        ("ｓｏｃｋｓ", Slot::Legwear),
        ("靴", Slot::Shoes),
        ("ブーツ", Slot::Shoes),
        ("N00_007_03_Shoes_01_CLOTH", Slot::Shoes),
        ("ShoeSole", Slot::Shoes),
        ("髪飾り", Slot::Accessories),
        ("ヘアピン", Slot::Accessories),
        ("ブラックリボン", Slot::Accessories),
        ("Necklace", Slot::Accessories),
        ("acc_hat", Slot::Accessories),
        ("肌", Slot::Body),
        ("顔", Slot::Body),
        ("髪", Slot::Body),
        ("白目", Slot::Body),
        ("N00_000_00_Body_00_SKIN (Instance)", Slot::Body),
        ("N00_000_00_FaceMouth_00_FACE (Instance)", Slot::Body),
        ("N00_000_Hair_00_HAIR (Instance)", Slot::Body),
        ("EyeHighlight", Slot::Body),
        ("mat_07", Slot::Other),
        ("", Slot::Other),
        ("String", Slot::Other),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(name, expected)| {
            let guessed = Slot::guess([*name]);
            (guessed != *expected).then(|| format!("{name}: {guessed:?}, expected {expected:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn an_english_alias_guesses_when_the_name_does_not() {
    assert_eq!(Slot::guess(["材質3", "skirt"]), Slot::Bottom);
    assert_eq!(Slot::guess(["靴", "hair"]), Slot::Shoes);
}

#[test]
fn slot_ids_round_trip() {
    for slot in Slot::ALL {
        assert_eq!(Slot::from_id(slot.id()), Some(slot));
    }
}
