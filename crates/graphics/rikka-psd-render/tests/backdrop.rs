use rikka_psd::{
    Adjustment, BlendMode, ChannelId, Color, ColorMode, Compression, Depth, Document, Effects,
    Group, Info, Knockout, Layer, LayerKind, LayerMask, Node, NodePath, Plane, Rect, Shadow,
    Stroke,
};
use rikka_psd_render::{Raster, Renderer};

const WIDTH: u32 = 23;

const HEIGHT: u32 = 17;

const DOCUMENTS: u64 = 1000;

const DEEPEST: usize = 3;

const BLENDS: [BlendMode; 12] = [
    BlendMode::Normal,
    BlendMode::Normal,
    BlendMode::Multiply,
    BlendMode::Screen,
    BlendMode::Overlay,
    BlendMode::Darken,
    BlendMode::Difference,
    BlendMode::LinearBurn,
    BlendMode::Dissolve,
    BlendMode::Hue,
    BlendMode::Luminosity,
    BlendMode::DarkerColor,
];

const GROUP_BLENDS: [BlendMode; 5] = [
    BlendMode::PassThrough,
    BlendMode::PassThrough,
    BlendMode::PassThrough,
    BlendMode::Normal,
    BlendMode::Multiply,
];

struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn byte(&mut self) -> u8 {
        self.next() as u8
    }

    fn pick<T: Clone>(&mut self, choices: &[T]) -> T {
        choices[self.below(choices.len() as u64) as usize].clone()
    }

    fn rect(&mut self) -> Rect {
        let left = self.below(u64::from(WIDTH) + 4) as i32 - 3;
        let top = self.below(u64::from(HEIGHT) + 4) as i32 - 3;
        let width = 1 + self.below(u64::from(WIDTH)) as u32;
        let height = 1 + self.below(u64::from(HEIGHT)) as u32;
        Rect::from_size(left, top, width, height)
    }

    fn plane(&mut self, bounds: Rect, alpha: bool) -> Plane {
        let style = self.below(3);
        let bytes: Vec<u8> = (0..bounds.area())
            .map(|_| match (alpha, style) {
                (true, 0) => u8::MAX,
                (true, 1) => self.pick(&[0, u8::MAX]),
                _ => self.byte(),
            })
            .collect();
        Plane::from_bytes(bounds.width(), bounds.height(), Depth::Eight, &bytes).expect("a plane")
    }

    fn paint(&mut self, layer: &mut Layer, bounds: Rect, transparent: bool) {
        let mut planes = Vec::with_capacity(4);
        if transparent {
            planes.push((ChannelId::Transparency, self.plane(bounds, true)));
        }
        for channel in 0..3 {
            planes.push((ChannelId::Color(channel), self.plane(bounds, false)));
        }
        layer
            .set_pixels(bounds, &planes, Compression::Rle)
            .expect("planes fit the bounds");
    }

    fn styled(&mut self, layer: &mut Layer) {
        if self.chance(30) {
            layer.opacity = self.byte();
        }
        if self.chance(20) {
            layer.set_fill_opacity(f32::from(self.byte()) / 255.0);
        }
        layer.clipping = self.chance(20);
        layer.set_visible(self.chance(92));
        if self.chance(20) {
            layer.set_info(Info::Knockout(
                self.pick(&[Knockout::Shallow, Knockout::Deep]),
            ));
        }
        if self.chance(15) {
            let bounds = self.rect();
            let plane = self.plane(bounds, false);
            let outside = self.pick(&[0, u8::MAX]);
            layer
                .set_mask(LayerMask::new(bounds, outside), &plane, Compression::Rle)
                .expect("a mask");
        }
    }

    fn pixel_layer(&mut self, name: String) -> Layer {
        let mut layer = Layer::new(name);
        let bounds = self.rect();
        self.paint(&mut layer, bounds, true);
        layer.blend_mode = self.pick(&BLENDS);
        self.styled(&mut layer);
        if self.chance(10) {
            let mut effects = Effects::new();
            match self.chance(50) {
                true => {
                    let mut shadow = Shadow::new(Color::BLACK);
                    shadow.size = self.below(4) as f64;
                    shadow.distance = self.below(4) as f64;
                    effects.drop_shadows.push(shadow);
                }
                false => effects.strokes.push(Stroke::new(
                    1.0 + self.below(3) as f64,
                    Color::rgb8(0, 0, 255),
                )),
            }
            layer.set_effects(Some(&effects));
        }
        layer
    }

    fn adjustment(&mut self, name: String) -> Layer {
        let mut layer = Layer::new(name);
        layer.set_info(Info::Adjustment(Adjustment::Invert));
        self.styled(&mut layer);
        layer
    }

    fn group(&mut self, name: String, depth: usize) -> Group {
        let mut group = Group::new(name.clone()).with_children(self.nodes(&name, depth + 1));
        group.set_blend_mode(self.pick(&GROUP_BLENDS));
        self.styled(&mut group.layer);
        group
    }

    fn nodes(&mut self, prefix: &str, depth: usize) -> Vec<Node> {
        let count = 1 + self.below(5);
        (0..count)
            .map(|index| {
                let name = format!("{prefix}/{index}");
                match self.below(100) {
                    roll if roll < 25 && depth < DEEPEST => Node::Group(self.group(name, depth)),
                    roll if roll < 35 => Node::Layer(self.adjustment(name)),
                    _ => Node::Layer(self.pixel_layer(name)),
                }
            })
            .collect()
    }

    fn document(&mut self) -> Document {
        let mut document = Document::new(WIDTH, HEIGHT, Depth::Eight, ColorMode::Rgb);
        if self.chance(40) {
            let mut background = Layer::new("Background");
            self.paint(&mut background, Rect::from_size(0, 0, WIDTH, HEIGHT), false);
            document.layers.push(Node::Layer(background));
        }
        let nodes = self.nodes("root", 0);
        document.layers.extend(nodes);
        document
    }
}

fn pixel_layers(nodes: &[Node], group: Option<&NodePath>, out: &mut Vec<NodePath>) {
    for (index, node) in nodes.iter().enumerate() {
        let path = group.map_or_else(|| NodePath::root(index), |group| group.child(index));
        match node {
            Node::Group(inner) => pixel_layers(&inner.children, Some(&path), out),
            Node::Layer(layer) if layer.kind() == LayerKind::Pixel => out.push(path),
            Node::Layer(_) => {}
        }
    }
}

fn identical(left: &Raster, right: &Raster) -> bool {
    (0..HEIGHT as i32).all(|y| {
        (0..WIDTH as i32).all(|x| {
            let bits = |raster: &Raster| {
                raster.pixel(x, y).map(|pixel| {
                    pixel
                        .iter()
                        .map(|value| value.to_bits())
                        .collect::<Vec<_>>()
                })
            };
            bits(left) == bits(right)
        })
    })
}

#[test]
fn rendering_over_a_backdrop_matches_a_full_render() {
    let mut rendered = 0;
    for seed in 0..DOCUMENTS {
        let mut seeded = Seeded(seed);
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
    let mut seeded = Seeded(7);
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
