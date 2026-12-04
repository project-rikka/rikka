use rikka_terminal_sprites::Coverage;

use crate::{CELLS, OPAQUE, at, drawn};

const DASHED: [char; 12] = ['┄', '┅', '┆', '┇', '┈', '┉', '┊', '┋', '╌', '╍', '╎', '╏'];

const DIAGONAL: [char; 3] = ['╱', '╲', '╳'];

const TOLERANCE: u8 = 2;

fn column(coverage: &Coverage, x: u32) -> Vec<u8> {
    (0..coverage.height()).map(|y| at(coverage, x, y)).collect()
}

fn row(coverage: &Coverage, y: u32) -> Vec<u8> {
    (0..coverage.width()).map(|x| at(coverage, x, y)).collect()
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= TOLERANCE)
}

fn joining() -> impl Iterator<Item = char> {
    ('\u{2500}'..='\u{257f}').filter(|glyph| !DASHED.contains(glyph) && !DIAGONAL.contains(glyph))
}

#[test]
fn every_edge_meets_its_neighbour_without_a_seam() {
    for cell in CELLS {
        let empty_side = vec![0; cell.1 as usize];
        let empty_top = vec![0; cell.0 as usize];
        let sides = ['─', '━', '═'].map(|glyph| column(&drawn(glyph, cell), 0));
        let tops = ['│', '┃', '║'].map(|glyph| row(&drawn(glyph, cell), 0));
        for glyph in joining() {
            let coverage = drawn(glyph, cell);
            let edges = [
                (column(&coverage, 0), &sides, &empty_side),
                (column(&coverage, cell.0 - 1), &sides, &empty_side),
                (row(&coverage, 0), &tops, &empty_top),
                (row(&coverage, cell.1 - 1), &tops, &empty_top),
            ];
            let mut reached = false;
            for (edge, canonical, empty) in edges {
                let blank = same(&edge, empty);
                reached |= !blank;
                assert!(
                    blank || canonical.iter().any(|profile| same(&edge, profile)),
                    "{glyph:?} at {cell:?} ends in {edge:?}, which no neighbour continues",
                );
            }
            assert!(reached, "{glyph:?} at {cell:?} reaches no edge");
        }
    }
}

#[test]
fn crossings_join_and_double_crossings_keep_their_gap() {
    for cell @ (width, height) in CELLS {
        let (x, y) = ((width - 1) / 2, (height - 1) / 2);
        let light = drawn('┼', cell);
        assert!(
            at(&light, x, y) >= OPAQUE,
            "'┼' at {cell:?} is open in the middle"
        );
        let double = drawn('╬', cell);
        assert_eq!(
            at(&double, x, y),
            0,
            "'╬' at {cell:?} is closed in the middle"
        );
        let corner = drawn('╔', cell);
        assert!(
            at(&corner, width - 1, y) == 0,
            "'╔' at {cell:?} fills the gap between its strokes",
        );
    }
}
