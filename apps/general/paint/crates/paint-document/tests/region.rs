use paint_document::{Area, Combine, Region, Shape};

const CANVAS: Area = Area::sized(40, 40);

fn spans(region: &Region, y: u32) -> Vec<(u32, u32)> {
    region
        .row(y)
        .iter()
        .map(|span| (span.start, span.end))
        .collect()
}

#[test]
fn intersect_and_xor_truth_tables() {
    let one = Region::rectangle(Area::new(0, 0, 3, 1));
    let other = Region::rectangle(Area::new(2, 0, 3, 1));

    assert_eq!(
        one.combine(Combine::Intersect, other.clone()).rectangular(),
        Some(Area::new(2, 0, 1, 1))
    );
    assert_eq!(
        spans(&one.combine(Combine::Xor, other.clone()), 0),
        [(0, 2), (3, 5)]
    );
    assert_eq!(one.combine(Combine::Replace, other.clone()), other);
}

#[test]
fn shapes_clip_to_canvas_and_ignore_nan() {
    let region = Shape::rectangle(-5.0, -5.0, 100.0, 10.0).region(Area::sized(8, 8));
    let broken = Shape::lasso([(f32::NAN, 1.0), (1.0, 1.0), (5.0, 1.0), (5.0, 5.0)]);

    assert_eq!(region.rectangular(), Some(Area::new(0, 0, 8, 5)));
    assert!(!broken.region(CANVAS).is_empty());
    assert!(
        Shape::ellipse(f32::INFINITY, 0.0, 4.0, 4.0)
            .region(CANVAS)
            .is_empty()
    );
}
