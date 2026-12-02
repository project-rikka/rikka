use rikka_psd::{
    ColorMode, Compression, Depth, Document, Info, Knot, Layer, Node, PathData, PathOperation,
    Point, Rect, Subpath, VectorMask,
};

use crate::support::{numbered, reds};

fn layered() -> Document {
    let mut document = Document::new(4, 3, Depth::Eight, ColorMode::Rgb);
    document
        .set_composite_rgba(&numbered(4, 3), Compression::Rle)
        .unwrap();
    let mut layer = Layer::new("ink");
    document
        .set_layer_rgba(&mut layer, 1, 1, &numbered(2, 2), Compression::Rle)
        .unwrap();
    let corner = Knot::corner(Point {
        x: 0.5,
        y: 1.0 / 3.0,
    });
    layer.set_info(Info::VectorMask(VectorMask::new(PathData::new(vec![
        Subpath::new(true, PathOperation::Combine, vec![corner]),
    ]))));
    document.layers.push(Node::Layer(layer));
    document
}

#[test]
fn crop_keeps_area_and_moves_layers() {
    let mut document = layered();

    document.crop(Rect::from_size(1, 1, 2, 2)).unwrap();

    assert_eq!((document.width, document.height), (2, 2));
    assert_eq!(reds(&document.composite_rgba().unwrap()), [5, 6, 9, 10]);
    let Node::Layer(layer) = &document.layers[0] else {
        panic!("expected layer");
    };
    assert_eq!(layer.bounds, Rect::from_size(0, 0, 2, 2));
    let Some(Info::VectorMask(mask)) = layer.find(b"vmsk") else {
        panic!("expected vector mask");
    };
    let anchor = mask.path.subpaths().next().unwrap().knots[0].anchor;
    assert!((anchor.x - 0.5).abs() < 1e-9 && anchor.y.abs() < 1e-9);
    let reread = Document::read(&document.to_bytes().unwrap()).unwrap();
    assert_eq!((reread.width, reread.height), (2, 2));
}
