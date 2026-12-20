use rikka_psd::{Depth, Document, Layer, Node, NodePath, Plane, Rect};
use rikka_psd_render::{Compositor, Renderer};

use crate::seeded::{Seeded, identical, pixel_layers};

const WIDTH: u32 = 23;

const HEIGHT: u32 = 17;

const DOCUMENTS: u64 = 400;

fn layer_mut<'a>(document: &'a mut Document, path: &NodePath) -> &'a mut Layer {
    match document.node_mut(path) {
        Some(Node::Layer(layer)) => layer,
        _ => unreachable!("the target is a pixel layer"),
    }
}

fn retouched(layer: &mut Layer, seed: u64) {
    let bounds = layer.bounds;
    if bounds.is_empty() {
        return;
    }
    let top = (seed % u64::from(bounds.height())) as i32;
    let down = 1 + (seed / 7 % u64::from(bounds.height() - top as u32)) as u32;
    let area = Rect::from_size(0, top, bounds.width(), down);
    let bytes: Vec<u8> = (0..area.area())
        .map(|index| (index.wrapping_mul(37) ^ seed) as u8)
        .collect();
    let plane =
        Plane::from_bytes(area.width(), area.height(), Depth::Eight, &bytes).expect("a plane");
    let ids: Vec<_> = layer
        .channels
        .iter()
        .map(|channel| channel.id)
        .filter(|id| layer.channel_bounds(*id) == bounds)
        .collect();
    for id in ids {
        layer
            .patch_channel(id, area, &plane)
            .expect("the patch fits");
    }
}

fn matches_full(compositor: &mut Compositor, document: &Document) -> bool {
    let full = Renderer::new(document).render().expect("a render");
    identical(compositor.render(document).expect("a render"), &full)
}

#[test]
fn incremental_composites_match_full_renders_after_edits() {
    let mut compared = 0;
    for seed in 0..DOCUMENTS {
        let mut seeded = Seeded::new(seed, WIDTH, HEIGHT);
        let mut document = seeded.document();
        let mut targets = Vec::new();
        pixel_layers(&document.layers, None, &mut targets);
        let mut compositor = Compositor::new();
        assert!(
            matches_full(&mut compositor, &document),
            "seed {seed}: first render"
        );
        assert!(
            matches_full(&mut compositor, &document),
            "seed {seed}: unchanged"
        );
        if targets.is_empty() {
            continue;
        }
        let target = seeded.pick(&targets);
        for round in 0..3 {
            retouched(layer_mut(&mut document, &target), seed * 3 + round);
            assert!(
                matches_full(&mut compositor, &document),
                "seed {seed}: rows of {target:?} retouched, round {round}"
            );
        }
        let bounds = seeded.rect();
        let layer = layer_mut(&mut document, &target);
        let transparent = layer.channel(rikka_psd::ChannelId::Transparency).is_some();
        seeded.paint(layer, bounds, transparent);
        assert!(
            matches_full(&mut compositor, &document),
            "seed {seed}: {target:?} repainted"
        );
        let other = seeded.pick(&targets);
        retouched(layer_mut(&mut document, &other), seed + 11);
        assert!(
            matches_full(&mut compositor, &document),
            "seed {seed}: another layer {other:?} retouched"
        );
        let layer = layer_mut(&mut document, &target);
        layer.opacity = layer.opacity.wrapping_add(40);
        assert!(
            matches_full(&mut compositor, &document),
            "seed {seed}: opacity of {target:?} changed"
        );
        compared += 1;
    }
    assert!(compared > DOCUMENTS / 2);
}
