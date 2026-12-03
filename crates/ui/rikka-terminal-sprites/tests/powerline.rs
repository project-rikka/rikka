use crate::{CELLS, OPAQUE, at, drawn};

#[test]
fn separators_close_flush_against_the_segment_they_end() {
    let flush = [
        ('\u{e0b0}', true),
        ('\u{e0b2}', false),
        ('\u{e0b4}', true),
        ('\u{e0b6}', false),
        ('\u{e0b8}', true),
        ('\u{e0ba}', false),
        ('\u{e0bc}', true),
        ('\u{e0be}', false),
    ];
    for cell @ (width, height) in CELLS {
        for (glyph, on_left) in flush {
            let coverage = drawn(glyph, cell);
            let x = if on_left { 0 } else { width - 1 };
            let middle = height / 2;
            assert!(
                at(&coverage, x, middle) >= OPAQUE,
                "{glyph:?} at {cell:?} leaves a seam beside its segment",
            );
        }
        for (glyph, on_left) in &flush[..4] {
            let coverage = drawn(*glyph, cell);
            let x = if *on_left { 0 } else { width - 1 };
            for y in 1..height - 1 {
                assert!(
                    at(&coverage, x, y) >= OPAQUE,
                    "{glyph:?} at {cell:?} leaves a seam beside its segment at row {y}",
                );
            }
        }
    }
}

#[test]
fn solid_separators_point_away_from_their_segment() {
    for cell @ (width, height) in CELLS {
        let right = drawn('\u{e0b0}', cell);
        assert_eq!(
            at(&right, width - 1, 0),
            0,
            "'\u{e0b0}' at {cell:?} is not a triangle"
        );
        assert!(
            at(&right, width - 1, height / 2) > 0,
            "'\u{e0b0}' at {cell:?} has no tip"
        );
        let left = drawn('\u{e0b6}', cell);
        assert_eq!(at(&left, 0, 0), 0, "'\u{e0b6}' at {cell:?} is not round");
        assert!(
            at(&left, 0, height / 2) > 0,
            "'\u{e0b6}' at {cell:?} has no apex"
        );
    }
}
