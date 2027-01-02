use rikka_compositor_geometry::{Logical, Point, Rect, Size};

#[test]
fn moving_by_whole_pixels_never_changes_the_rounding() {
    for scale in [1.1, 1.25, 1.5, 1.75, 2.25] {
        for start in [0.0, 0.3, 39.0, 58.5] {
            let at = |pixels: i32| {
                let x = start + f64::from(pixels) / scale;
                Point::<f64, Logical>::new(x, x).to_physical_edge(scale)
            };
            for pixels in -300..300 {
                assert_eq!(at(pixels).x, at(0).x + pixels, "{start} at {scale}");
            }
        }
    }
}

#[test]
fn adjoining_areas_meet_without_gap_or_overlap() {
    for scale in [1.1, 1.25, 1.5, 1.75, 2.25] {
        let column = |left: f64, width: f64| {
            Rect::<f64, Logical>::new(Point::new(left, 0.0), Size::new(width, 1.0))
                .to_physical_edges(scale)
        };
        for split in 1..200 {
            let (near, far) = (
                column(0.0, f64::from(split)),
                column(f64::from(split), 200.0 - f64::from(split)),
            );
            assert_eq!(near.loc.x + near.size.w, far.loc.x);
            assert_eq!(near.size.w + far.size.w, column(0.0, 200.0).size.w);
        }
    }
}
