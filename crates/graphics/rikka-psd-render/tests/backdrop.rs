use rikka_psd::{ChannelId, ColorMode, Depth, Document, Node, NodePath};
use rikka_psd_render::Renderer;

use crate::seeded::{Seeded, identical, pixel_layers};

const WIDTH: u32 = 23;

const HEIGHT: u32 = 17;

const DOCUMENTS: u64 = 1000;

#[test]
fn rendering_over_a_backdrop_matches_a_full_render() {
    let mut rendered = 0;
    for seed in 0..DOCUMENTS {
        let mut seeded = Seeded::new(seed, WIDTH, HEIGHT);
        let document = seeded.document();
        let mut targets = Vec::new();
        pixel_layers(&document.layers, None, &mut targets);
        if targets.is_empty() {
            continue;
        }
        let target = seeded.pick(&targets);
        let backdrop = Renderer::new(&document)
            .backdrop(&target)
            .expect("a backdrop");
        let unchanged = Renderer::new(&document);
        assert!(
            identical(
                &unchanged.render_over(&backdrop).expect("a render"),
                &unchanged.render().expect("a render")
            ),
            "seed {seed}: the unchanged document differs over its backdrop"
        );
        let mut edited = document.clone();
        let Some(Node::Layer(layer)) = edited.node_mut(&target) else {
            unreachable!("the target is a pixel layer");
        };
        let bounds = seeded.rect();
        let transparent = layer.channel(ChannelId::Transparency).is_some();
        seeded.paint(layer, bounds, transparent);
        let renderer = Renderer::new(&edited);
        assert!(
            identical(
                &renderer.render_over(&backdrop).expect("a render"),
                &renderer.render().expect("a render")
            ),
            "seed {seed}: the edited layer {target:?} differs over its backdrop"
        );
        rendered += 1;
    }
    assert!(rendered > DOCUMENTS / 2);
}

#[test]
fn a_moved_layer_falls_back_to_a_full_render() {
    let mut seeded = Seeded::new(7, WIDTH, HEIGHT);
    let mut document = Document::new(WIDTH, HEIGHT, Depth::Eight, ColorMode::Rgb);
    for index in 0..3 {
        let mut layer = seeded.pixel_layer(format!("layer {index}"));
        layer.set_visible(true);
        layer.clipping = false;
        document.layers.push(Node::Layer(layer));
    }
    let backdrop = Renderer::new(&document)
        .backdrop(&NodePath::root(2))
        .expect("a backdrop");
    document.layers.truncate(2);
    let renderer = Renderer::new(&document);
    assert!(identical(
        &renderer.render_over(&backdrop).expect("a render"),
        &renderer.render().expect("a render")
    ));
}
