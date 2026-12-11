use rikka_text_layout::{LayoutParams, ParagraphLayout, Wrap};

use crate::support::{layout_text, natural_width, params};

const MARK: &str = "\u{2026}";

fn elided(text: &str, width: f32) -> ParagraphLayout {
    layout_text(
        text,
        &LayoutParams {
            width: Some(width),
            wrap: Wrap::None,
            ellipsize: true,
            ..params()
        },
    )
}

fn assert_fits(layout: &ParagraphLayout, width: f32) {
    assert_eq!(layout.rows().len(), 1);
    let row = &layout.rows()[0];
    assert!(row.is_elided(), "{:?}", layout.visible_text());
    assert!(row.width() <= width + 0.01, "{} > {width}", row.width());
    let glyphs = layout.row_glyphs(row);
    let left = glyphs
        .iter()
        .map(|glyph| glyph.x)
        .fold(f32::INFINITY, f32::min);
    let right = glyphs
        .iter()
        .map(|glyph| glyph.x + glyph.advance)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        left >= -0.01 && right <= width + 0.01,
        "{left}..{right} in {width}"
    );
    let visible = layout.visible_text();
    assert!(visible.ends_with(MARK), "{visible:?}");
    let prefix = &visible[..visible.len() - MARK.len()];
    assert!(layout.text().starts_with(prefix));
    assert_eq!(prefix, prefix.trim_end(), "trailing spaces are trimmed");
    assert_eq!(row.text_range(), 0..prefix.len());
}

fn mark_glyph_x(layout: &ParagraphLayout) -> (f32, f32, f32) {
    let row = &layout.rows()[0];
    let glyphs = layout.row_glyphs(row);
    let mark = glyphs
        .iter()
        .find(|glyph| glyph.start == glyph.end)
        .expect("no ellipsis glyph drawn");
    let others = glyphs.iter().filter(|glyph| glyph.start != glyph.end);
    let min = others
        .clone()
        .map(|glyph| glyph.x)
        .fold(f32::INFINITY, f32::min);
    let max = others
        .map(|glyph| glyph.x)
        .fold(f32::NEG_INFINITY, f32::max);
    (mark.x, min, max)
}

#[test]
fn ltr_ellipsis_cuts_at_grapheme_and_fits() {
    let text = "The quick brown fox jumps over the lazy dog";
    for width in [60.0, 97.0, 150.0, 233.0] {
        let layout = elided(text, width);
        assert_fits(&layout, width);
        let visible = layout.visible_text();
        let drawn = natural_width(&visible);
        assert!(
            (layout.width() - drawn).abs() < 0.5,
            "{} vs {drawn}",
            layout.width()
        );
        let prefix = &visible[..visible.len() - MARK.len()];
        let next = &text[..text[prefix.len()..]
            .char_indices()
            .find(|(_, character)| !character.is_whitespace())
            .map_or(text.len(), |(offset, character)| {
                prefix.len() + offset + character.len_utf8()
            })];
        assert!(
            natural_width(&format!("{next}{MARK}")) > width - 0.5,
            "{next:?} would also have fit in {width}"
        );
    }
    let (mark, _, max) = mark_glyph_x(&elided(text, 120.0));
    assert!(mark > max, "the ellipsis ends the row");
}
