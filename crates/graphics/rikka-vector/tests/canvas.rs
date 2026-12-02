use rikka_types::{Color, Point, Rect};
use rikka_vector::{
    Area, BlendMode, Canvas, Composite, Contours, FillRule, Gradient, GradientShape, Interpolation,
    Paint, Path, Spread, Stop, Transform,
};

const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::rgba(0.0, 0.0, 1.0, 1.0);

fn rect(x: f32, y: f32, width: f32, height: f32) -> Path {
    let mut path = Path::new();
    path.add_rect(Rect::new(x, y, width, height));
    path
}

fn pixel(canvas: &Canvas, x: u32, y: u32) -> [u8; 4] {
    let at = (y * canvas.width() + x) as usize * 4;
    canvas.pixels()[at..at + 4].try_into().expect("four bytes")
}

fn ink(canvas: &Canvas) -> f32 {
    let alpha: u32 = canvas
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| u32::from(pixel[3]))
        .sum();
    alpha as f32 / 255.0
}

fn canvas(width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::new();
    canvas.begin(width, height);
    canvas
}

#[test]
fn fills_cover_the_exact_area_under_either_rule() {
    let mut nested = rect(2.25, 2.5, 20.0, 12.0);
    nested.add_rect(Rect::new(6.0, 5.0, 8.0, 4.0));
    for (rule, area) in [
        (FillRule::NonZero, 240.0),
        (FillRule::EvenOdd, 240.0 - 32.0),
    ] {
        let mut canvas = canvas(32, 20);
        canvas
            .fill(&nested, &Transform::IDENTITY, rule, &Paint::Solid(RED))
            .expect("fills");
        assert!(
            (ink(&canvas) - area).abs() < 0.5,
            "{rule:?}: {}",
            ink(&canvas)
        );
        assert_eq!(pixel(&canvas, 4, 4), [255, 0, 0, 255]);
        let hole = pixel(&canvas, 10, 7)[3];
        assert_eq!(hole, if rule == FillRule::EvenOdd { 0 } else { 255 });
    }
}

#[test]
fn clips_bound_layers_and_layers_fade_and_blend() {
    let mut canvas = canvas(20, 20);
    let whole = rect(0.0, 0.0, 20.0, 20.0);
    canvas
        .fill(
            &whole,
            &Transform::IDENTITY,
            FillRule::NonZero,
            &Paint::Solid(BLUE),
        )
        .expect("fills");
    canvas
        .push_clip(
            &rect(5.0, 5.0, 10.0, 10.0),
            &Transform::IDENTITY,
            FillRule::NonZero,
            Contours::Overlapping,
        )
        .expect("clips");
    canvas.push_layer();
    canvas
        .fill(
            &whole,
            &Transform::IDENTITY,
            FillRule::NonZero,
            &Paint::Solid(RED),
        )
        .expect("fills");
    canvas.pop_layer(&Composite::faded(0.5));
    canvas.pop_clip();
    assert_eq!(pixel(&canvas, 2, 2), [0, 0, 255, 255]);
    let mixed = pixel(&canvas, 10, 10);
    assert!(
        (126..=129).contains(&mixed[0]) && (126..=129).contains(&mixed[2]),
        "{mixed:?}"
    );

    canvas.push_layer_within(Area {
        left: 0,
        top: 0,
        width: 4,
        height: 4,
    });
    canvas.paint(&Paint::Solid(RED), &Transform::IDENTITY);
    canvas.pop_layer(&Composite::blending(BlendMode::Screen));
    assert_eq!(pixel(&canvas, 1, 1), [255, 0, 255, 255]);
    assert_eq!(pixel(&canvas, 4, 4), [0, 0, 255, 255]);
}

#[test]
fn gradients_interpolate_in_their_space_and_spread() {
    let stops = [
        Stop {
            offset: 0.0,
            color: RED,
        },
        Stop {
            offset: 1.0,
            color: BLUE,
        },
    ];
    let linear = |spread, interpolation| Gradient {
        shape: GradientShape::Linear {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
        },
        stops: &stops,
        spread,
        interpolation,
        transform: Transform::IDENTITY,
    };
    let render = |gradient: Gradient<'_>| {
        let mut canvas = canvas(30, 2);
        canvas.paint(&Paint::Gradient(gradient), &Transform::IDENTITY);
        canvas
    };

    let padded = render(linear(Spread::Pad, Interpolation::Srgb));
    assert_eq!(pixel(&padded, 5, 0), [115, 0, 140, 255]);
    assert_eq!(pixel(&padded, 25, 0), [0, 0, 255, 255]);

    let light = render(linear(Spread::Pad, Interpolation::LinearLight));
    let middle = pixel(&light, 5, 0);
    assert!(middle[0] > 160 && middle[2] > 180, "{middle:?}");

    let repeated = render(linear(Spread::Repeat, Interpolation::Srgb));
    assert_eq!(pixel(&repeated, 15, 0), pixel(&repeated, 5, 0));
    let reflected = render(linear(Spread::Reflect, Interpolation::Srgb));
    assert_eq!(pixel(&reflected, 14, 0), pixel(&reflected, 5, 0));

    let radial = render(Gradient {
        shape: GradientShape::Radial {
            start_center: Point::new(15.0, 1.0),
            start_radius: 0.0,
            end_center: Point::new(15.0, 1.0),
            end_radius: 10.0,
        },
        ..linear(Spread::Pad, Interpolation::Srgb)
    });
    assert!(pixel(&radial, 15, 1)[0] > 230);
    assert_eq!(pixel(&radial, 28, 1), [0, 0, 255, 255]);
}
