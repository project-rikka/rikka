use rikka_psd::BlendMode;
use rikka_psd_render::{refresh_composite, render_rgba};

use crate::support::*;
use paint_document::{Action, Error, Layer, PixelChange};

fn layer_named(document: &Document, name: &str) -> LayerId {
    fn find(layers: &[Layer], name: &str) -> Option<LayerId> {
        layers.iter().find_map(|layer| match layer.name == name {
            true => Some(layer.id),
            false => find(&layer.children, name),
        })
    }
    find(&document.layers(), name).unwrap_or_else(|| panic!("no layer named {name}"))
}

fn refused(document: &mut Document, edit: Edit) -> Error {
    document.apply(&edit).expect_err("a refused edit")
}

fn stack(layers: Vec<(&str, [u8; 4], BlendMode, u8)>) -> rikka_psd::Document {
    let mut document = rikka_psd::Document::new(2, 2, PsdDepth::Eight, ColorMode::Rgb);
    for (name, color, blend, opacity) in layers {
        let mut record = rikka_psd::Layer::new(name);
        document
            .set_layer_rgba(&mut record, 0, 0, &filled(2, 2, color), Compression::Rle)
            .expect("a layer");
        record.blend_mode = blend;
        record.opacity = opacity;
        document.layers.push(Node::Layer(record));
    }
    document
}

fn opened_stack(name: &str, document: &rikka_psd::Document) -> Document {
    let mut stored = document.clone();
    refresh_composite(&mut stored).expect("a composite");
    let path = write_fixture(name, &stored.to_bytes().expect("a document"));
    Document::open(&path, &imaging()).expect("an open document")
}

fn rendered(document: &rikka_psd::Document) -> Vec<u8> {
    render_rgba(document).expect("a render").to_rgba8()
}

fn close(left: &[u8], right: &[u8]) {
    assert_eq!(left.len(), right.len());
    for (a, b) in left.iter().zip(right) {
        assert!(a.abs_diff(*b) <= 1, "{left:?} differs from {right:?}");
    }
}

#[test]
fn opacity_and_blend_match_psd_render() {
    let source = stack(vec![
        ("paper", BLUE, BlendMode::Normal, 255),
        ("ink", RED, BlendMode::Normal, 255),
    ]);
    let mut document = opened_stack("restyle.psd", &source);
    let ink = layer_named(&document, "ink");

    edit(
        &mut document,
        Edit::SetOpacity {
            layer: ink,
            opacity: 0.5,
        },
    );
    edit(
        &mut document,
        Edit::SetBlend {
            layer: ink,
            blend: BlendMode::Screen,
        },
    );
    let renamed = edit(
        &mut document,
        Edit::RenameLayer {
            layer: ink,
            name: String::from("glow"),
        },
    );

    assert_eq!(renamed.pixels, PixelChange::Unchanged);
    assert!(renamed.layers);
    let expected = stack(vec![
        ("paper", BLUE, BlendMode::Normal, 255),
        ("glow", RED, BlendMode::Screen, 128),
    ]);
    close(&whole_pixels(&document), &rendered(&expected));
    assert_eq!(
        &document.history().actions()[1..],
        [
            Action::LayerOpacity,
            Action::LayerBlend,
            Action::RenameLayer
        ]
    );
    assert!(matches!(
        refused(
            &mut document,
            Edit::SetBlend {
                layer: ink,
                blend: BlendMode::PassThrough,
            },
        ),
        Error::PassThroughOutsideGroup
    ));
    edit(&mut document, Edit::Undo);
    edit(&mut document, Edit::Undo);
    edit(&mut document, Edit::Undo);
    assert_eq!(first_pixel(&document), RED);
}
