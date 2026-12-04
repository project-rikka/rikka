use rikka_psd::{BlendMode, ChannelId, ColorMode, Compression, Depth, Node, Plane, Rect};

const PATTERN_RUN: u32 = 8;

const BLENDS: [BlendMode; 5] = [
    BlendMode::Normal,
    BlendMode::Normal,
    BlendMode::Normal,
    BlendMode::Multiply,
    BlendMode::Screen,
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fixture {
    pub(crate) layers: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Fixture {
    pub(crate) fn document(&self) -> rikka_psd::Document {
        let mut document =
            rikka_psd::Document::new(self.width, self.height, Depth::Eight, ColorMode::Rgb);
        for index in 0..self.layers {
            document.layers.push(Node::Layer(self.layer(index)));
        }
        document
    }

    fn layer(&self, index: usize) -> rikka_psd::Layer {
        let name = match index {
            0 => String::from("Background"),
            _ => format!("Layer {index}"),
        };
        let mut layer = rikka_psd::Layer::new(name);
        let mut planes = Vec::with_capacity(4);
        if index > 0 {
            planes.push((ChannelId::Transparency, self.alpha(index)));
        }
        for channel in 0..3u16 {
            planes.push((ChannelId::Color(channel), self.color(index, channel)));
        }
        layer
            .set_pixels(
                Rect::from_size(0, 0, self.width, self.height),
                &planes,
                Compression::Rle,
            )
            .expect("planes match the layer bounds");
        if index > 0 {
            layer.blend_mode = BLENDS[index % BLENDS.len()];
            layer.opacity = if index % 7 == 6 { 180 } else { u8::MAX };
        }
        layer
    }

    fn color(&self, index: usize, channel: u16) -> Plane {
        let step = [3u32, 5, 7][usize::from(channel)];
        let shift = index as u32 * 37 + u32::from(channel) * 11;
        self.plane(|x, y| ((x / PATTERN_RUN) * step + (y / PATTERN_RUN) * (step + 2) + shift) as u8)
    }

    fn alpha(&self, index: usize) -> Plane {
        let (width, height) = (self.width as f32, self.height as f32);
        let turn = index as f32 * 0.61;
        let centre = (
            width * (0.5 + 0.3 * turn.cos()),
            height * (0.5 + 0.3 * turn.sin()),
        );
        let radius = (width * 0.35, height * 0.35);
        self.plane(|x, y| {
            let dx = (x as f32 - centre.0) / radius.0;
            let dy = (y as f32 - centre.1) / radius.1;
            let distance = dx * dx + dy * dy;
            match distance {
                inside if inside < 0.8 => u8::MAX,
                edge if edge < 1.0 => 128,
                _ => 0,
            }
        })
    }

    fn plane(&self, value: impl Fn(u32, u32) -> u8) -> Plane {
        let mut bytes = Vec::with_capacity(self.width as usize * self.height as usize);
        for y in 0..self.height {
            bytes.extend((0..self.width).map(|x| value(x, y)));
        }
        Plane::from_bytes(self.width, self.height, Depth::Eight, &bytes)
            .expect("bytes match the plane")
    }
}
