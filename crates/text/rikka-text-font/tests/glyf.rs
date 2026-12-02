use crate::support::Path;
use rikka_test_fonts::Writer;
use rikka_text_font::{Bounds, Error, Font, GlyphId, Location, OutlineScratch, Tag};
fn glyph(font: &Font<'_>, character: char) -> GlyphId {
    font.charmap().unwrap().map(u32::from(character)).unwrap()
}

fn draw(font: &Font<'_>, glyph: GlyphId, location: &Location) -> (Path, Bounds) {
    let mut path = Path::default();
    font.outline(glyph, location, &mut OutlineScratch::new(), &mut path)
        .unwrap();
    let bounds = path.bounds();
    (path, bounds)
}

#[test]
fn composite_glyphs_place_components() {
    let data = rikka_test_fonts::font_bytes("InterVariable.ttf");
    let font = Font::new(&data).unwrap();
    let (base, base_bounds) = draw(&font, glyph(&font, 'A'), &Location::default());
    let (accented, accented_bounds) = draw(&font, glyph(&font, 'Á'), &Location::default());
    assert!(accented.contour_count() > base.contour_count());
    assert_eq!(accented_bounds.y_min, base_bounds.y_min);
    assert!(accented_bounds.y_max > base_bounds.y_max + 200.0);
    assert!(
        accented_bounds.x_min <= base_bounds.x_min && accented_bounds.x_max >= base_bounds.x_max
    );
    let base_segments = &base.segments[..];
    assert!(
        accented
            .segments
            .windows(base_segments.len())
            .any(|window| window == base_segments)
    );
}

#[test]
fn variable_outlines_follow_weight_axis() {
    let data = rikka_test_fonts::font_bytes("InterVariable.ttf");
    let font = Font::new(&data).unwrap();
    let wght = Tag::new(b"wght");
    let l = glyph(&font, 'l');
    let (_, thin) = draw(&font, l, &font.location([(wght, 100.0)]));
    let (_, regular) = draw(&font, l, &font.location([(wght, 400.0)]));
    let (_, black) = draw(&font, l, &font.location([(wght, 900.0)]));
    assert!(thin.width() < regular.width() && regular.width() < black.width());
    assert!(font.location([(wght, 400.0)]).is_default());
    assert_eq!(draw(&font, l, &Location::default()).1, regular);
}

#[test]
fn deeply_nested_composites_are_cut_off() {
    let glyph_count = 40u16;
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for glyph in 0..glyph_count {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        let mut record = Writer::new();
        record.i16(-1).i16(0).i16(0).i16(100).i16(100);
        let child = (glyph + 1) % glyph_count;
        record.u16(0x0023).u16(child).i16(1).i16(1);
        record.u16(0x0003).u16(child).i16(2).i16(2);
        glyf.extend_from_slice(&record.finish());
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    let mut head = vec![0u8; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let data = crate::support::sfnt(
        glyph_count,
        &[(b"head", head), (b"glyf", glyf), (b"loca", loca)],
    );
    let font = Font::new(&data).unwrap();
    let mut path = Path::default();
    assert_eq!(
        font.outline(
            GlyphId(0),
            &Location::default(),
            &mut OutlineScratch::new(),
            &mut path
        ),
        Err(Error::Malformed)
    );
}
