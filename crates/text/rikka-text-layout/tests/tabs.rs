use rikka_text_layout::{Glyph, LayoutParams, Paragraph, ParagraphLayout, Wrap};

use crate::support::{assert_close, inter, params, wrapped};

const CELLS: usize = 2000;
const TAB_WIDTH: u16 = 4;
const FAR_PRECISION: f32 = 0.05;

fn laid(cell: &str, params: &LayoutParams) -> ParagraphLayout {
    let text = format!("{cell}\t").repeat(CELLS);
    Paragraph::new(&text, &inter())
        .tab_width(TAB_WIDTH)
        .shape()
        .layout(params)
}

fn cell_starts(layout: &ParagraphLayout, cell: &str) -> Vec<(usize, Glyph)> {
    let stride = cell.len() + 1;
    layout
        .rows()
        .iter()
        .enumerate()
        .flat_map(|(row, line)| {
            layout
                .row_glyphs(line)
                .iter()
                .filter(move |glyph| (glyph.start as usize).is_multiple_of(stride))
                .map(move |glyph| (row, glyph))
        })
        .collect()
}

fn assert_on_stops(layout: &ParagraphLayout, cell: &str) {
    let mut starts = cell_starts(layout, cell);
    assert_eq!(starts.len(), CELLS, "every cell starts with a glyph");
    starts.sort_by(|one, other| (one.0, one.1.x).partial_cmp(&(other.0, other.1.x)).unwrap());
    let stop = starts[1].1.x - starts[0].1.x;
    assert!(stop > 0.0, "cells are separated by a tab stop");
    for pair in starts.windows(2) {
        let ((row, glyph), (next_row, next)) = (pair[0], pair[1]);
        let gap = next.x - glyph.x;
        assert!(
            row != next_row || (gap - stop).abs() < FAR_PRECISION,
            "cells sit one tab stop apart: {gap} is not {stop}"
        );
    }
}

#[test]
fn many_tabs_put_cells_on_stops() {
    let layout = laid("ab", &params());
    assert_eq!(layout.rows().len(), 1);
    assert_on_stops(&layout, "ab");
}

#[test]
fn many_tabs_put_right_to_left_cells_on_stops() {
    let layout = laid("אב", &params());
    assert_eq!(layout.rows().len(), 1);
    assert_on_stops(&layout, "אב");
}

#[test]
fn wrapped_tabs_restart_stops_on_each_row() {
    let layout = laid("ab", &wrapped(900.0, Wrap::Word));
    assert!(layout.rows().len() > 10);
    assert_on_stops(&layout, "ab");
    let mut firsts = vec![f32::INFINITY; layout.rows().len()];
    for (row, glyph) in cell_starts(&layout, "ab") {
        firsts[row] = firsts[row].min(glyph.x);
    }
    for first in firsts {
        assert_close(first, 0.0, "each row starts at its first stop");
    }
}
