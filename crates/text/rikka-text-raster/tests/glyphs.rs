use crate::support::glyph;
use crate::support::ink;
use rikka_test_fonts::font_bytes;
use rikka_text_font::OutlineScratch;
use rikka_text_font::{Font, Location};
use rikka_text_raster::{GlyphImage, GlyphImageKind, GlyphRequest, Rasterizer};

fn render(font: &Font<'_>, request: &GlyphRequest<'_>) -> GlyphImage {
    let mut image = GlyphImage::new();
    assert_eq!(
        Rasterizer::new().render_outline(font, request, &mut image),
        Ok(())
    );
    image
}

#[test]
fn latin_masks_match_scaled_bounds() {
    let data = font_bytes("InterVariable.ttf");
    let font = Font::new(&data).unwrap();
    let mut scratch = OutlineScratch::new();
    for character in ['a', 'e', 'g', 'W', 'Q', '@', 'i'] {
        let id = glyph(&font, character);
        let bounds = font
            .glyph_bounds(id, &Location::default(), &mut scratch)
            .unwrap();
        let mut inks = Vec::new();
        for ppem in [12.0f32, 16.0, 24.0, 48.0] {
            let image = render(&font, &GlyphRequest::new(id, ppem));
            let scale = ppem / f32::from(font.units_per_em());
            assert_eq!(image.kind(), GlyphImageKind::Mask);
            let near = |actual: i32, expected: f32| (actual as f32 - expected).abs() <= 1.0;
            assert!(
                near(image.left(), (bounds.x_min * scale).floor()),
                "{character} left at {ppem}"
            );
            assert!(
                near(image.top(), (bounds.y_max * scale).ceil()),
                "{character} top at {ppem}"
            );
            let right = image.left() + image.width() as i32;
            let bottom = image.top() - image.height() as i32;
            assert!(
                near(right, (bounds.x_max * scale).ceil()),
                "{character} right at {ppem}"
            );
            assert!(
                near(bottom, (bounds.y_min * scale).floor()),
                "{character} bottom at {ppem}"
            );
            if ppem >= 24.0 {
                assert_eq!(
                    image.pixels().iter().max(),
                    Some(&255),
                    "{character} at {ppem}"
                );
            }
            inks.push(ink(&image) / f64::from(ppem * ppem));
        }
        for value in &inks {
            assert!(
                (value / inks[3] - 1.0).abs() < 0.05,
                "{character}: {inks:?}"
            );
        }
    }
}
