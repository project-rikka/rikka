use rikka_figure::{Form, Frame, Look, Shape};
use rikka_types::{Color, Point};

use crate::support::*;
use paint_document::{AddMethod, Figure, FigureChange, FigureEdit};

fn white(name: &str, width: u32, height: u32) -> Document {
    opened_picture(name, width, &vec![WHITE; (width * height) as usize])
}

fn block(document: &Document, rect: (f32, f32, f32, f32), color: [u8; 4]) -> Figure {
    let (x, y, width, height) = rect;
    Figure::new(
        document.figure_ids().next(),
        Form::Shape {
            shape: Shape::Rectangle { radius: 0.0 },
            frame: Frame::from_corners(Point::new(x, y), Point::new(x + width, y + height)),
            look: Look {
                fill: Some(Color::rgba8(color[0], color[1], color[2], color[3])),
                outline: None,
            },
        },
    )
}

fn add(document: &mut Document, layer: LayerId, figures: Vec<Figure>) -> Change {
    edit(
        document,
        Edit::Figures {
            layer,
            change: FigureEdit::Add {
                figures,
                by: AddMethod::Draw,
            },
        },
    )
}

#[test]
fn conflicting_or_missing_objects_are_rejected() {
    let mut document = white("refused.png", 20, 20);
    let bottom = bottom(&document);
    let square = block(&document, (2.0, 2.0, 10.0, 10.0), RED);
    add(&mut document, bottom, vec![square.clone()]);

    let again = Edit::Figures {
        layer: bottom,
        change: FigureEdit::Add {
            figures: vec![square.clone()],
            by: AddMethod::Paste,
        },
    };
    assert!(document.apply(&again).is_err());
    let stranger = block(&document, (0.0, 0.0, 4.0, 4.0), RED);
    let missing = Edit::Figures {
        layer: bottom,
        change: FigureEdit::Change {
            figures: vec![stranger],
            by: FigureChange::Restyle,
        },
    };
    assert!(document.apply(&missing).is_err());
    assert_eq!(document.history().actions().len(), 2);
}

#[test]
fn save_rasterizes_shapes() {
    let mut document = white("saved.png", 20, 20);
    let bottom = bottom(&document);
    let square = block(&document, (2.0, 2.0, 10.0, 10.0), RED);
    add(&mut document, bottom, vec![square]);
    let path = folder("figured").join("saved.png");

    document
        .save(&path, &paint_document::Saving::default())
        .expect("a save");

    let reopened = Document::open(&path, &imaging()).expect("the saved picture");
    assert_eq!(pixel_at(&reopened, 6, 6), RED);
    assert!(reopened.layers()[0].figures.is_empty());
    assert_eq!(document.layers()[0].figures.len(), 1);
}

#[test]
fn objects_ride_along_when_their_layer_transforms() {
    let mut document = white("riding.png", 20, 20);
    let below = bottom(&document);
    let layer = edit(
        &mut document,
        Edit::NewLayer {
            above: below,
            name: "shapes".to_owned(),
        },
    )
    .layer
    .expect("a layer");
    let square = block(&document, (2.0, 2.0, 4.0, 4.0), RED);
    add(&mut document, layer, vec![square]);
    edit(
        &mut document,
        Edit::Develop {
            layer,
            recipe: Recipe::new().then(rikka_image_edit::Reposition::new([
                [2.0, 0.0, 1.0],
                [0.0, 2.0, 3.0],
                [0.0, 0.0, 1.0],
            ])),
        },
    );
    let layers = document.layers();
    let figure = &layers[0].figures[0];
    let bounds = figure.form.bounds();
    assert_eq!(
        (bounds.x(), bounds.y(), bounds.width(), bounds.height()),
        (5.0, 7.0, 8.0, 8.0)
    );
    assert_eq!(
        document.layer_extent(layer).expect("an extent"),
        Some(paint_document::Area::new(5, 7, 8, 8))
    );
}
