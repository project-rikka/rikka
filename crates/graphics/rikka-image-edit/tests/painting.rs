use crate::support::{at, close, developed, flat};
use rikka_image_edit::{
    Brush, BrushStroke, FillRule, Ink, Marking, Marks, Path, PathMark, Picture, Recipe,
};
use rikka_types::{Color, Point};

const WHITE: [u8; 4] = [255, 255, 255, 255];

fn painted(picture: &Picture, marks: impl IntoIterator<Item = Marking>) -> Picture {
    developed(picture, Recipe::new().then(Marks::new(marks)))
}

fn stroke(brush: Brush, ink: Ink, points: &[(f32, f32)]) -> Marking {
    let point = |(x, y): (f32, f32)| Point::new(x, y);
    BrushStroke::from_points(brush, ink, points.iter().copied().map(point))
        .expect("stroke has points")
        .into()
}

fn red(picture: &Picture, x: u32, y: u32) -> u8 {
    at(picture, x, y)[0]
}

#[test]
fn overlapping_stroke_capped_at_opacity() {
    let white = flat(80, 40, WHITE);
    let brush = Brush {
        hardness: 0.6,
        opacity: 0.5,
        ..Brush::new(16.0)
    };
    let once = painted(
        &white,
        [stroke(
            brush,
            Ink::Paint(Color::BLACK),
            &[(10.0, 20.0), (70.0, 20.0)],
        )],
    );
    let scrubbed = painted(
        &white,
        [stroke(
            brush,
            Ink::Paint(Color::BLACK),
            &[
                (10.0, 20.0),
                (70.0, 20.0),
                (10.0, 21.0),
                (70.0, 19.0),
                (40.0, 20.0),
            ],
        )],
    );

    assert!(close(red(&once, 40, 20), 128, 2), "{}", red(&once, 40, 20));
    assert!(
        close(red(&scrubbed, 40, 20), 128, 2),
        "{}",
        red(&scrubbed, 40, 20)
    );
    let along: Vec<u8> = (20..60).map(|x| red(&once, x, 25)).collect();
    let (low, high) = (
        along.iter().min().copied().unwrap_or_default(),
        along.iter().max().copied().unwrap_or_default(),
    );
    assert!(high - low <= 1, "no beading along edge: {along:?}");
}

#[test]
fn filled_edge_uses_area_coverage() {
    let white = flat(32, 32, WHITE);
    let square = Path::polygon([
        Point::new(4.0, 4.0),
        Point::new(20.5, 4.0),
        Point::new(20.5, 20.0),
        Point::new(4.0, 20.0),
    ]);
    let smooth = painted(
        &white,
        [PathMark::new(square.clone())
            .filled(Color::BLACK, FillRule::NonZero)
            .into()],
    );
    let jagged = painted(
        &white,
        [PathMark::new(square)
            .filled(Color::BLACK, FillRule::NonZero)
            .antialiased(false)
            .into()],
    );

    assert_eq!(red(&smooth, 19, 10), 0);
    assert!(
        close(red(&smooth, 20, 10), 128, 2),
        "{}",
        red(&smooth, 20, 10)
    );
    assert_eq!(red(&smooth, 21, 10), 255);
    assert!(matches!(red(&jagged, 20, 10), 0 | 255));
}
