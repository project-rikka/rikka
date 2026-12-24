use rikka_text_layout::LayoutParams;

use crate::support::{assert_close, layout_text, params};

const SPACING: f32 = 3.0;

fn spaced(params: LayoutParams) -> LayoutParams {
    LayoutParams {
        letter_spacing: SPACING,
        ..params
    }
}

fn widening(text: &str) -> f32 {
    layout_text(text, &spaced(params())).width() - layout_text(text, &params()).width()
}

#[test]
fn combining_mark_cluster_spaced_once() {
    assert_close(widening("e\u{301}a"), 2.0 * SPACING, "two clusters");
}

#[test]
fn characters_without_width_are_not_spaced() {
    assert_close(widening("a\u{200B}b"), 2.0 * SPACING, "a zero-width space");
}
