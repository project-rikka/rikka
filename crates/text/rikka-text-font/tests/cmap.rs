use rikka_text_font::{FontFile, GlyphId, VariantGlyph};

#[test]
fn every_mapping_round_trips_through_lookup() {
    for file in [
        "NotoSansCJK-VF.otf.ttc",
        "Font Awesome 7 Brands-Regular-400.otf",
        "NotoNaskhArabicUI.ttf",
        "NotoColorEmoji.ttf",
    ] {
        let data = rikka_test_fonts::font_bytes(file);
        let font = FontFile::new(&data).unwrap().face(0).unwrap();
        let charmap = font.charmap().unwrap();
        let mut previous = None;
        let mut count = 0;
        charmap.for_each_mapping(|codepoint, glyph| {
            assert!(
                previous.is_none_or(|previous| codepoint > previous),
                "{file} {codepoint:#x}"
            );
            assert!(glyph.0 < font.glyph_count() && glyph != GlyphId::NOTDEF);
            assert_eq!(charmap.map(codepoint), Some(glyph), "{file} {codepoint:#x}");
            previous = Some(codepoint);
            count += 1;
        });
        assert!(count > 300, "{file}");
    }
}

#[test]
fn ideographic_variation_sequences_select_variant_glyphs() {
    let data = rikka_test_fonts::font_bytes("NotoSansCJK-VF.otf.ttc");
    let font = FontFile::new(&data).unwrap().face(0).unwrap();
    let charmap = font.charmap().unwrap();
    let base = charmap.map(0x845B).unwrap();
    let Some(VariantGlyph::Glyph(variant)) = charmap.map_variant(0x845B, 0xE0100) else {
        panic!("U+845B U+E0100 has no variant glyph");
    };
    assert_ne!(variant, base);
    assert_eq!(
        charmap.map_variant(0x845B, 0xE0101),
        Some(VariantGlyph::UseDefault)
    );
    assert_eq!(charmap.map_variant(0x41, 0xE0100), None);
}
