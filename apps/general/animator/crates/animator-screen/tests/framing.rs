use animator_screen::{Fit, Framing};
use glam::Vec2;

use crate::close;

#[test]
fn fits_keep_the_source_shape_on_any_surface() {
    let cases = [
        (Fit::Stretch, 2.0, 1.0, Vec2::ONE),
        (Fit::Fit, 2.0, 1.0, Vec2::new(1.0, 2.0)),
        (Fit::Fit, 0.5, 1.0, Vec2::new(2.0, 1.0)),
        (Fit::Fill, 2.0, 1.0, Vec2::new(0.5, 1.0)),
        (Fit::Fill, 0.5, 1.0, Vec2::new(1.0, 0.5)),
        (Fit::Fill, 16.0 / 9.0, 16.0 / 9.0, Vec2::ONE),
        (Fit::Fit, 0.0, 1.0, Vec2::ONE),
    ];
    for (fit, source, surface, scale) in cases {
        let framing = Framing::new(fit, source, surface);
        assert!(
            close(framing.scale, scale),
            "{fit:?} {source} on {surface}: {framing:?}"
        );
        assert!(
            close(framing.source_at(Vec2::splat(0.5)), Vec2::splat(0.5)),
            "{fit:?} keeps the source centred: {framing:?}"
        );
    }
}

#[test]
fn fitted_sources_leave_bars_and_filled_sources_crop() {
    let fitted = Framing::new(Fit::Fit, 2.0, 1.0);
    assert!(fitted.source_at(Vec2::new(0.5, 0.1)).y < 0.0, "a bar above");
    assert!(fitted.source_at(Vec2::new(0.5, 0.9)).y > 1.0, "a bar below");
    let filled = Framing::new(Fit::Fill, 2.0, 1.0);
    let left = filled.source_at(Vec2::new(0.0, 0.5));
    assert!(
        left.x > 0.0 && left.x < 0.5,
        "the sides are cropped: {left}"
    );
}
