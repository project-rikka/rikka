use rikka_psd::{
    Adjustment, BlendMode, ChannelId, Color, ColorMode, Compression, Depth, Document, Effects,
    Group, Info, Knockout, Layer, LayerKind, LayerMask, Node, NodePath, Plane, Rect, Shadow,
    Stroke,
};
use rikka_psd_render::Raster;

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

pub(crate) struct Seeded {
    state: u64,
    width: u32,
    height: u32,
}

impl Seeded {
    pub(crate) fn new(seed: u64, width: u32, height: u32) -> Seeded {
        Seeded {
            state: seed,
            width,
            height,
        }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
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

    pub(crate) fn pick<T: Clone>(&mut self, choices: &[T]) -> T {
        choices[self.below(choices.len() as u64) as usize].clone()
    }

    pub(crate) fn rect(&mut self) -> Rect {
        let (width, height) = (u64::from(self.width), u64::from(self.height));
        let left = self.below(width + 4) as i32 - 3;
        let top = self.below(height + 4) as i32 - 3;
        let wide = 1 + self.below(width) as u32;
        let tall = 1 + self.below(height) as u32;
        Rect::from_size(left, top, wide, tall)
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

    pub(crate) fn paint(&mut self, layer: &mut Layer, bounds: Rect, transparent: bool) {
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

    pub(crate) fn pixel_layer(&mut self, name: String) -> Layer {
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

    pub(crate) fn document(&mut self) -> Document {
        let mut document = Document::new(self.width, self.height, Depth::Eight, ColorMode::Rgb);
        if self.chance(40) {
            let mut background = Layer::new("Background");
            let bounds = Rect::from_size(0, 0, self.width, self.height);
            self.paint(&mut background, bounds, false);
            document.layers.push(Node::Layer(background));
        }
        let nodes = self.nodes("root", 0);
        document.layers.extend(nodes);
        document
    }
}

pub(crate) fn pixel_layers(nodes: &[Node], group: Option<&NodePath>, out: &mut Vec<NodePath>) {
    for (index, node) in nodes.iter().enumerate() {
        let path = group.map_or_else(|| NodePath::root(index), |group| group.child(index));
        match node {
            Node::Group(inner) => pixel_layers(&inner.children, Some(&path), out),
            Node::Layer(layer) if layer.kind() == LayerKind::Pixel => out.push(path),
            Node::Layer(_) => {}
        }
    }
}

pub(crate) fn identical(left: &Raster, right: &Raster) -> bool {
    let bits = |raster: &Raster, x: i32, y: i32| {
        raster.pixel(x, y).map(|pixel| {
            pixel
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>()
        })
    };
    (left.width(), left.height()) == (right.width(), right.height())
        && (0..left.height() as i32)
            .all(|y| (0..left.width() as i32).all(|x| bits(left, x, y) == bits(right, x, y)))
}
