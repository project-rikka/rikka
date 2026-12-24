use rikka_test_property::{Property, Source};
use rikka_text_layout::{
    Affinity, Align, Cursor, LayoutParams, Movement, Paragraph, ParagraphLayout, StyleSpan, Weight,
    Wrap,
};

use crate::support::inter;

const PIECES: [&str; 14] = [
    "word",
    " ",
    "\n",
    "\r\n",
    "\t",
    "日本語、",
    "\u{5E9}\u{5DC}\u{5D5}\u{5DD}",
    "\u{633}\u{644}\u{627}\u{645}",
    "\u{915}\u{94D}\u{937}\u{93F}",
    "👩‍👩‍👧",
    "e\u{301}",
    "\u{200B}",
    "\u{2067}",
    "averylongwordthatneverends",
];

#[derive(Debug)]
struct Case {
    text: String,
    spans: Vec<StyleSpan>,
    params: LayoutParams,
    points: Vec<(f32, f32)>,
    picks: Vec<usize>,
}

fn boundary(source: &mut Source, text: &str) -> usize {
    text.floor_char_boundary(source.below(text.len() + 1))
}

fn span(source: &mut Source, text: &str) -> StyleSpan {
    let (one, other) = (boundary(source, text), boundary(source, text));
    let span = StyleSpan::new(one.min(other)..one.max(other)).underline(source.bool());
    match source.below(3) {
        0 => span.weight(Weight::BOLD),
        1 => span.font_size(source.pick(&[9.0, 40.0])),
        _ => span,
    }
}

fn case(source: &mut Source) -> Case {
    let text = source.text_of(&PIECES, 0..=10);
    let spans = source.vec(0..=3, |source| span(source, &text));
    let params = LayoutParams {
        width: source
            .chance(0.8)
            .then(|| source.pick(&[0.0, 1.0, 12.0, 40.0, 90.5, 300.0])),
        wrap: source.pick(&[Wrap::WordOrGlyph, Wrap::Word, Wrap::Glyph, Wrap::None]),
        align: source.pick(&[
            None,
            Some(Align::Left),
            Some(Align::Right),
            Some(Align::Center),
            Some(Align::Justified),
            Some(Align::End),
        ]),
        ellipsize: source.bool(),
        letter_spacing: source.pick(&[0.0, 0.0, 2.0, -1.0]),
        ..LayoutParams::new(16.0, 22.0)
    };
    let points = source.vec(1..=4, |source| {
        (source.float(-20.0..=320.0), source.float(-20.0..=200.0))
    });
    let picks = source.vec(2..=4, |source| boundary(source, &text));
    Case {
        text,
        spans,
        params,
        points,
        picks,
    }
}

fn assert_rows_hold_the_text(layout: &ParagraphLayout) {
    let text = layout.text();
    let mut at = 0;
    for row in layout.rows() {
        let range = row.text_range();
        assert!(range.start >= at && range.end >= range.start, "{range:?}");
        if !layout.is_elided() {
            let skipped = &text[at..range.start];
            assert!(
                skipped.chars().all(char::is_whitespace),
                "{skipped:?} is on no row"
            );
        }
        at = range.end;
        assert!(row.left().is_finite() && row.width().is_finite());
    }
    if !layout.is_elided() {
        assert!(
            text[at..].chars().all(char::is_whitespace),
            "{at} on no row"
        );
    }
    for glyph in layout.all_glyphs().iter() {
        assert!(glyph.x.is_finite() && glyph.y.is_finite(), "{glyph:?}");
    }
}

fn assert_steps_end(layout: &ParagraphLayout, from: Cursor, movement: Movement) {
    let mut cursor = from;
    let most = 4 * layout.text().len() + 8;
    for _ in 0..most {
        match layout.visual_step(cursor, movement) {
            Some(next) => cursor = next,
            None => return,
        }
        assert!(layout.text().is_char_boundary(cursor.index));
    }
    panic!("the caret never reaches an end {movement:?} of {from:?}");
}

#[test]
fn any_text_lays_out_and_edits() {
    Property::new().cases(1024).check(case, |case| {
        let style = inter();
        let shaped = Paragraph::new(&case.text, &style)
            .spans(&case.spans)
            .shape();
        let layout = shaped.layout(&case.params);
        assert_rows_hold_the_text(&layout);
        assert!(shaped.min_content_width(&case.params).is_finite());
        let _ = layout.visible_text();
        for (x, y) in case.points {
            let hit = layout.hit(x, y);
            assert!(case.text.is_char_boundary(hit.index));
            assert!(layout.caret(hit).x.is_finite());
        }
        for &pick in &case.picks {
            for affinity in [Affinity::Before, Affinity::After] {
                let cursor = Cursor::new(pick, affinity);
                assert!(layout.caret(cursor).x.is_finite());
                assert_steps_end(&layout, cursor, Movement::Right);
                assert_steps_end(&layout, cursor, Movement::Left);
            }
        }
        let mut rects = Vec::new();
        layout.selection_rects(case.picks[0]..case.picks[1], &mut rects);
        for rect in rects {
            assert!(rect.x.is_finite() && rect.width.is_finite(), "{rect:?}");
            assert!(
                rect.width >= -0.01 || case.params.letter_spacing < 0.0,
                "{rect:?}"
            );
        }
    });
}
