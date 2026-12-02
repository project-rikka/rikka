use rikka_text_shape::BufferFlags;

use crate::support::{Request, glyphs, nominal_glyph, shape_text, shape_with};
use rikka_test_fonts::loaded_font;

const DOTTED_CIRCLE: u32 = 0x25CC;

#[test]
fn lone_vowel_gets_dotted_circle_unless_disabled() {
    let data = loaded_font("NotoSansDevanagari.ttf");
    let circle = nominal_glyph(data, DOTTED_CIRCLE);
    let circles = |flags| {
        glyphs(&shape_with(
            data,
            "\u{93F}",
            &Request {
                flags,
                ..Request::default()
            },
        ))
        .iter()
        .filter(|&&glyph| glyph == circle)
        .count()
    };
    assert_eq!(circles(BufferFlags::empty()), 1);
    assert_eq!(circles(BufferFlags::BEGINNING_OF_TEXT), 1);
    assert_eq!(circles(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE), 0);
}

#[test]
fn reph_moves_after_base_consonant() {
    let data = loaded_font("NotoSansDevanagari.ttf");
    let shaped = shape_text(data, "र्क");
    assert_eq!(shaped.len(), 2);
    assert_eq!(shaped[0].glyph, nominal_glyph(data, 0x0915));
    assert_ne!(shaped[1].glyph, nominal_glyph(data, 0x0930));
}

#[test]
fn bengali_ra_phala_uses_contextual_blwf() {
    let data = loaded_font("NotoSansBengali.ttf");
    let shaped = shape_text(data, "ন্ত্র");
    assert_eq!(shaped.len(), 2);
    assert!(!glyphs(&shaped).contains(&nominal_glyph(data, 0x09B0)));
}
