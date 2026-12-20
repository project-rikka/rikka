use rikka_image_edit::{Brush, BrushStroke, Ink, Marks, Operation, Recipe};
use rikka_types::{Color, Point};

use crate::support::*;
use paint_document::{Action, PixelChange};

fn across(brush: Brush, ink: Ink, y: f32, width: f32) -> Recipe {
    let stroke = BrushStroke::from_points(brush, ink, [Point::new(0.0, y), Point::new(width, y)])
        .expect("stroke has points");
    Recipe::new().then(Marks::new([stroke]))
}

#[test]
fn brush_stroke_is_one_history_entry() {
    let mut document = opened_picture("brush.png", 8, &[WHITE; 64]);
    let bottom = bottom(&document);

    let change = develop(
        &mut document,
        bottom,
        across(Brush::new(3.0), Ink::Paint(Color::BLACK), 4.5, 8.0),
    );

    assert_eq!(change.pixels, PixelChange::Content);
    assert_eq!(pixel_at(&document, 3, 4), [0, 0, 0, 255]);
    assert_eq!(pixel_at(&document, 3, 0), WHITE);
    assert!(matches!(
        document.history().actions(),
        [Action::Open, Action::Develop(Operation::Marks(_))]
    ));
    edit(&mut document, Edit::Undo);
    assert_eq!(pixel_at(&document, 3, 4), WHITE);
    edit(&mut document, Edit::Redo);
    assert_eq!(pixel_at(&document, 3, 4), [0, 0, 0, 255]);
}

fn canvas_psd(name: &str, sheets: &[[u8; 4]]) -> Document {
    let mut psd = rikka_psd::Document::new(32, 16, PsdDepth::Eight, ColorMode::Rgb);
    for (index, color) in sheets.iter().enumerate() {
        let mut sheet = rikka_psd::Layer::new(format!("sheet {index}"));
        psd.set_layer_rgba(&mut sheet, 0, 0, &filled(32, 16, *color), Compression::Rle)
            .expect("a layer");
        psd.layers.push(Node::Layer(sheet));
    }
    let path = write_fixture(name, &psd.to_bytes().expect("a document"));
    Document::open(&path, &imaging()).expect("an open document")
}

fn saved_bytes(document: &mut Document, name: &str) -> Vec<u8> {
    let path = folder("saved").join(name);
    document
        .save(&path, &paint_document::Saving::default())
        .expect("a save");
    std::fs::read(path).expect("the saved bytes")
}

fn sheets_edits(document: &Document) -> Vec<Edit> {
    let mut ids: Vec<LayerId> = document.layers().iter().map(|layer| layer.id).collect();
    ids.sort();
    let (paper, ink) = (ids[0], ids[1]);
    vec![
        Edit::Develop {
            layer: ink,
            recipe: across(Brush::new(1.0), Ink::Paint(Color::BLACK), 3.5, 20.0),
        },
        Edit::Develop {
            layer: ink,
            recipe: across(Brush::new(2.0), Ink::Paint(Color::WHITE), 11.0, 8.0),
        },
        Edit::Develop {
            layer: paper,
            recipe: across(Brush::new(1.0), Ink::Paint(Color::WHITE), 7.5, 32.0),
        },
        Edit::SetOpacity {
            layer: ink,
            opacity: 0.5,
        },
        Edit::Undo,
    ]
}

#[test]
fn composites_after_edits_match_a_full_render() {
    let sheets = [BLUE, [255, 0, 0, 128]];
    let mut document = canvas_psd("composited.psd", &sheets);
    let edits = sheets_edits(&document);
    whole_pixels(&document);
    for (step, change) in edits.iter().enumerate() {
        edit(&mut document, change.clone());
        let composited = whole_pixels(&document);
        let mut replayed = canvas_psd(&format!("replayed {step}.psd"), &sheets);
        for change in &edits[..=step] {
            edit(&mut replayed, change.clone());
        }
        let saved = saved_bytes(&mut replayed, &format!("step {step}.psd"));
        let psd = rikka_psd::Document::read(&saved).expect("a saved document");
        let full = rikka_psd_render::render_rgba(&psd)
            .expect("a full render")
            .to_rgba8();
        assert!(composited == full, "step {step}");
    }
}

#[test]
fn strokes_on_a_psd_layer_store_what_a_fresh_develop_stores() {
    let strokes = [
        across(Brush::new(1.0), Ink::Paint(Color::BLACK), 2.5, 32.0),
        across(Brush::new(1.0), Ink::Paint(Color::WHITE), 9.5, 6.0),
        across(Brush::new(2.0), Ink::Paint(Color::BLACK), 13.0, 3.0),
    ];
    let mut chained = canvas_psd("chained.psd", &[BLUE]);
    let mut fresh = canvas_psd("fresh.psd", &[BLUE]);
    let layer = bottom(&chained);

    for stroke in &strokes {
        develop(&mut chained, layer, stroke.clone());
        develop(&mut fresh, layer, stroke.clone());
        edit(&mut fresh, Edit::Undo);
        edit(&mut fresh, Edit::Redo);
    }

    assert_eq!(whole_pixels(&chained), whole_pixels(&fresh));
    assert!(saved_bytes(&mut chained, "chained.psd") == saved_bytes(&mut fresh, "fresh.psd"));
}
