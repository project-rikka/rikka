use crate::support::{at, developed, flat};
use rikka_image_edit::{Mark, Marks, Recipe, ShapeStyle, Tool};
use rikka_types::{Color, Point};

fn drawn(tool: Tool, from: Point, to: Point) -> Mark {
    let mut mark = Mark::new(tool, Color::rgba(1.0, 0.0, 0.0, 1.0), 6.0, from);
    mark.extend_to(to);
    mark
}

#[test]
fn filled_shapes_cover_interior() {
    let white = flat(60, 60, [255, 255, 255, 255]);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);
    for tool in [Tool::Rectangle, Tool::Ellipse] {
        let solid =
            drawn(tool, Point::new(10.0, 10.0), Point::new(50.0, 50.0)).styled(ShapeStyle::Fill);
        let marked = developed(&white, Recipe::new().then(Marks::new([solid])));
        assert_eq!(
            at(&marked, 30, 30),
            [255, 0, 0, 255],
            "{tool:?} is filled with its ink"
        );
        assert_eq!(
            at(&marked, 30, 5),
            [255, 255, 255, 255],
            "{tool:?} stays inside"
        );

        let framed = drawn(tool, Point::new(10.0, 10.0), Point::new(50.0, 50.0))
            .styled(ShapeStyle::FillAndOutline { fill: blue });
        let marked = developed(&white, Recipe::new().then(Marks::new([framed])));
        assert_eq!(
            at(&marked, 30, 30),
            [0, 0, 255, 255],
            "{tool:?} is filled with its fill"
        );
        assert_eq!(
            at(&marked, 30, 10),
            [255, 0, 0, 255],
            "{tool:?} is outlined in its ink"
        );
    }
}
