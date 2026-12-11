use rikka_test_fonts::loaded_font;
use rikka_text_font::{FontFile, Location};
use rikka_text_shape::{Buffer, Direction, SegmentProperties, ShapeFace};
use rikka_text_unicode::{Script, TextAnalysis};

type Output = Vec<(u16, u32, i32, i32, i32, bool)>;

fn output(buffer: &Buffer) -> Output {
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| {
            (
                info.glyph().0,
                info.cluster(),
                position.x_advance,
                position.x_offset,
                position.y_offset,
                info.unsafe_to_break(),
            )
        })
        .collect()
}

#[test]
fn analyzed_characters_shape_like_text() {
    let cases = [
        (
            "NotoSans.ttf",
            Script::Latin,
            "e\u{301}x\u{200d}y office \u{fe0f}ﬁ",
            false,
        ),
        (
            "NotoSansArabic.ttf",
            Script::Arabic,
            "السلام عليكم\u{200c}ب",
            true,
        ),
        ("NotoSansHebrew.ttf", Script::Hebrew, "שָׁלוֹם עוֹלָם", true),
        (
            "NotoSansDevanagari.ttf",
            Script::Devanagari,
            "क्षत्रिय हिन्दी\u{200d}",
            false,
        ),
        ("NotoSansBengali.ttf", Script::Bengali, "বাংলা ক্ষ্ম", false),
    ];
    for (file, script, text, rtl) in cases {
        let font = FontFile::new(loaded_font(file)).unwrap().face(0).unwrap();
        let face = ShapeFace::new(font, Location::default());
        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let plan = face.plan(
            &SegmentProperties::new(script).with_direction(direction),
            &[],
        );
        let start = text.char_indices().nth(2).unwrap().0;
        let mut decoded = Buffer::new();
        decoded.push_str(&text[start..], start as u32);
        plan.shape(&mut decoded);
        let mut analysis = TextAnalysis::new();
        analysis.analyze(text);
        let mut analyzed = Buffer::new();
        analyzed.push_characters(analysis.within(start..text.len()));
        plan.shape(&mut analyzed);
        assert_eq!(output(&analyzed), output(&decoded), "{file}: {text:?}");
    }
}
