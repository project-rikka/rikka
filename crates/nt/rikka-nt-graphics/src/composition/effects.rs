use rikka_nt_motion::area::overlap;
use rikka_nt_motion::{Kind, Quantity, Way};
use std::sync::Arc;

use super::animation::Moment;
use super::filters::{Curve, Filter, Lamp, Meeting, blurred};
use super::picture::{Contents, Picture};
use super::resources::Resource;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    Nothing,
    Effect(usize),
    Brush(usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Effect {
    kind: EffectKind,
    inputs: Vec<Input>,
    settings: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Named {
    effect: usize,
    offset: usize,
    kind: Kind,
    mapping: Mapping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mapping {
    Direct,
    Component(usize),
    Degrees,
    WithoutAlpha,
}

impl Mapping {
    fn of(number: u32) -> Self {
        const FIRST_COMPONENT: u32 = 2;
        const LAST_COMPONENT: u32 = 5;
        const RADIANS_TO_DEGREES: u32 = 7;
        const COLOR_TO_VECTOR3: u32 = 9;
        match number {
            FIRST_COMPONENT..=LAST_COMPONENT => {
                Self::Component((number - FIRST_COMPONENT) as usize)
            }
            RADIANS_TO_DEGREES => Self::Degrees,
            COLOR_TO_VECTOR3 => Self::WithoutAlpha,
            _ => Self::Direct,
        }
    }

    fn start(self) -> usize {
        match self {
            Self::Component(index) => index * size_of::<f32>(),
            _ => 0,
        }
    }

    fn apply(self, value: &Quantity) -> Quantity {
        const COLORS: usize = 3;
        match self {
            Self::Degrees => value.map(f32::to_degrees),
            Self::WithoutAlpha => Quantity::new(Kind::Vector3, &value.first::<COLORS>()),
            Self::Direct | Self::Component(_) => *value,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Graph {
    effects: Vec<Effect>,
    named: Vec<Named>,
}

macro_rules! effects {
    ($($name:ident = $identifier:literal, $len:literal, $count:literal, [$(($property:literal, $offset:literal)),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum EffectKind {
            $($name,)*
        }

        impl EffectKind {
            fn of(identifier: u32) -> Option<Self> {
                match identifier {
                    $($identifier => Some(Self::$name),)*
                    _ => None,
                }
            }

            fn settings_len(self) -> usize {
                match self {
                    $(Self::$name => $len,)*
                }
            }

            fn property_count(self) -> usize {
                match self {
                    $(Self::$name => $count,)*
                }
            }

            fn place_of(self, property: u32) -> Option<usize> {
                match (self, property) {
                    $($((Self::$name, $property) => Some($offset),)*)*
                    _ => None,
                }
            }
        }
    };
}

effects! {
    Move = 0x6aa9_7485, 36, 4, [(2, 8), (3, 32)];
    AlphaMask = 0xc80e_cff0, 0, 0, [];
    Arithmetic = 0xfc15_1437, 20, 2, [(0, 0)];
    Blend = 0x81c5_b77b, 4, 1, [];
    Border = 0x2a2d_49c0, 8, 2, [];
    ColorMatrix = 0x921f_03d6, 88, 3, [];
    Composite = 0x48fc_9f51, 4, 1, [];
    Contrast = 0xb648_a78a, 8, 2, [(0, 0)];
    CrossFade = 0x12f5_75e8, 4, 1, [(0, 0)];
    DistantDiffuse = 0x3e7e_fd62, 40, 7, [];
    DistantSpecular = 0x428c_1ee5, 44, 8, [];
    Exposure = 0xb56c_8cfa, 4, 1, [(0, 0)];
    Flood = 0x61c2_3c20, 16, 1, [(0, 0)];
    GammaTransfer = 0x4094_44c4, 56, 17, [(0, 0), (1, 4), (2, 8), (4, 12), (5, 16), (6, 20), (8, 24), (9, 28), (10, 32), (12, 36), (13, 40), (14, 44)];
    Blur = 0x1feb_6d69, 12, 3, [(0, 0)];
    Grayscale = 0x36dd_e0eb, 0, 0, [];
    Hue = 0x0f44_58ec, 4, 1, [(0, 0)];
    Invert = 0xe0c3_784d, 0, 0, [];
    LinearTransfer = 0xad47_c8fd, 40, 13, [(0, 0), (1, 4), (3, 8), (4, 12), (6, 16), (7, 20), (9, 24), (10, 28)];
    LuminanceToAlpha = 0x4125_1ab7, 0, 0, [];
    Opacity = 0x811d_79a4, 8, 1, [(0, 0)];
    PointDiffuse = 0xb9e3_03c3, 44, 6, [];
    PointSpecular = 0x09c3_ca26, 48, 7, [];
    Saturation = 0x5cb2_d9cf, 4, 1, [(0, 0)];
    SceneLighting = 0x91bb_5e52, 20, 5, [];
    Sepia = 0x3a1a_f410, 8, 2, [(0, 0)];
    SpotDiffuse = 0x818a_1105, 64, 9, [];
    SpotSpecular = 0xedae_421e, 68, 10, [];
    Temperature = 0x8917_6087, 8, 2, [(0, 0), (1, 4)];
    Tint = 0x3631_2b17, 20, 2, [(0, 0)];
    Noise = 0x6152_dfc6, 16, 2, [(0, 0), (1, 8)];
}

struct Bytes<'memory>(&'memory [u8]);

impl<'memory> Bytes<'memory> {
    fn take(&mut self, len: usize) -> Option<&'memory [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn word(&mut self) -> Option<u32> {
        let bytes = self.take(size_of::<u32>())?;
        bytes.try_into().ok().map(u32::from_le_bytes)
    }

    fn count(&mut self) -> Option<usize> {
        const MOST: usize = 4096;
        let count = self.word()? as usize;
        (count <= MOST).then_some(count)
    }
}

impl Graph {
    pub(super) fn read(bytes: &[u8]) -> Option<Self> {
        let graph = Self::read_from(&mut Bytes(bytes));
        if graph.is_none() {
            tracing::warn!(?bytes, "effects are not understood");
        }
        graph
    }

    fn read_from(bytes: &mut Bytes<'_>) -> Option<Self> {
        for _ in 0..bytes.count()? {
            bytes.word()?;
            bytes.take(1)?;
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for _ in 0..bytes.count()? {
            let members = (0..bytes.count()?)
                .map(|_| bytes.word().map(|member| member as usize))
                .collect::<Option<_>>()?;
            groups.push(members);
            for _ in 0..bytes.count()? {
                bytes.take(8)?;
            }
            bytes.take(1)?;
        }
        let effects = (0..bytes.count()?)
            .map(|_| Effect::read(bytes, &groups))
            .collect::<Option<Vec<_>>>()?;
        let mut named = Vec::new();
        for _ in 0..bytes.count()? {
            let [effect, property, kind, mapping] =
                [bytes.word()?, bytes.word()?, bytes.word()?, bytes.word()?];
            let kind = Kind::of(kind)?;
            let effect = effect as usize;
            let start = effects.get(effect)?.kind.place_of(property);
            let Some(start) = start else {
                tracing::debug!(effect, property, "number of effect does not move");
                continue;
            };
            let mapping = Mapping::of(mapping);
            named.push(Named {
                effect,
                offset: start + mapping.start(),
                kind,
                mapping,
            });
        }
        Some(Self { effects, named })
    }

    fn with(&self, set: Option<&Resource>, moment: &Moment) -> Self {
        let mut graph = self.clone();
        let Some(set) = set else {
            return graph;
        };
        for (number, named) in (0..).zip(&self.named) {
            if !set.properties.contains_key(&number) {
                continue;
            }
            let Some(value) = set.quantity(number, named.kind, moment) else {
                continue;
            };
            let value = named.mapping.apply(&value);
            let settings = &mut graph.effects[named.effect].settings;
            for (place, part) in (named.offset..).step_by(4).zip(value.parts()) {
                if let Some(bytes) = settings.get_mut(place..place + 4) {
                    bytes.copy_from_slice(&part.to_le_bytes());
                }
            }
        }
        graph
    }

    pub(super) fn reach(&self, set: Option<&Resource>, moment: &Moment) -> f32 {
        let graph = self.with(set, moment);
        let blurs = graph
            .effects
            .iter()
            .filter(|effect| effect.kind == EffectKind::Blur);
        blurs.map(|blur| blur.number(0) * DEVIATIONS_SEEN).sum()
    }

    pub(super) fn draw(
        &self,
        set: Option<&Resource>,
        ground: &Ground<'_>,
        moment: &Moment,
    ) -> Option<Arc<Picture>> {
        let graph = self.with(set, moment);
        let mut drawn = vec![None; graph.effects.len()];
        for (index, effect) in graph.effects.iter().enumerate() {
            let inputs = effect
                .inputs
                .iter()
                .filter_map(|input| match input {
                    Input::Nothing => None,
                    Input::Effect(other) => Some(drawn.get(*other).cloned().flatten()),
                    Input::Brush(number) => Some((ground.input)(*number)),
                })
                .collect::<Option<Vec<_>>>()?;
            drawn[index] = effect.draw(inputs, ground);
        }
        drawn.pop().flatten()
    }
}

pub(super) const DEVIATIONS_SEEN: f32 = 3.0;

pub(super) struct Ground<'inputs> {
    pub(super) extent: [u32; 2],
    pub(super) density: f32,
    pub(super) covered: [f32; 4],
    pub(super) input: &'inputs dyn Fn(usize) -> Option<Arc<Picture>>,
}

impl Ground<'_> {
    fn size(&self) -> [f32; 2] {
        self.extent.map(|len| len as f32 / self.density)
    }
}

impl Effect {
    fn read(bytes: &mut Bytes<'_>, groups: &[Vec<usize>]) -> Option<Self> {
        const IDENTIFIER_LEN: usize = 16;
        const NOTHING: u32 = 0;
        const IN_GROUP: u32 = 1;
        const OF_BRUSH: u32 = 2;
        let identifier = bytes.take(IDENTIFIER_LEN)?;
        let identifier = u32::from_le_bytes(*identifier.first_chunk()?);
        let kind = EffectKind::of(identifier)?;
        bytes.word()?;
        let inputs = (0..bytes.count()?)
            .map(|_| {
                let (from, index) = (bytes.word()?, bytes.word()? as usize);
                Some(match from {
                    NOTHING => Input::Nothing,
                    IN_GROUP => Input::Effect(index),
                    OF_BRUSH => Input::Brush(index),
                    _ => Input::Effect(*groups.get(index)?.last()?),
                })
            })
            .collect::<Option<_>>()?;
        const FLAGS_LEN: usize = 2;
        bytes.take(kind.property_count() * FLAGS_LEN)?;
        let settings = bytes.take(kind.settings_len())?.to_vec();
        Some(Self {
            kind,
            inputs,
            settings,
        })
    }

    fn number(&self, offset: usize) -> f32 {
        f32::from_bits(self.integer(offset))
    }

    fn integer(&self, offset: usize) -> u32 {
        let bytes = self.settings.get(offset..offset + size_of::<u32>());
        bytes
            .and_then(|bytes| bytes.try_into().ok())
            .map_or(0, u32::from_le_bytes)
    }

    fn is_on(&self, offset: usize) -> bool {
        self.settings.get(offset).is_some_and(|byte| *byte != 0)
    }

    fn numbers<const LEN: usize>(&self, offset: usize) -> [f32; LEN] {
        std::array::from_fn(|index| self.number(offset + index * size_of::<f32>()))
    }

    fn sun(&self) -> Lamp {
        Lamp::distant(self.number(0), self.number(4))
    }

    fn lamp(&self) -> Lamp {
        Lamp::Point(self.numbers(0))
    }

    fn spot(&self) -> Lamp {
        let [focus, angle] = self.numbers(24);
        Lamp::spot(self.numbers(0), self.numbers(12), focus, angle)
    }

    fn light(&self, lamp: Lamp, offset: usize, is_shine: bool, ground: &Ground<'_>) -> Filter {
        let shine = is_shine.then(|| self.number(offset));
        let offset = offset + if is_shine { size_of::<f32>() } else { 0 };
        let [amount, _height, r, g, b] = self.numbers(offset);
        let size = ground.size();
        let [left, top, ..] = ground.covered;
        Filter::Light {
            lamp,
            amount,
            color: [r, g, b],
            shine,
            size,
            corner: [-left * size[0], -top * size[1]],
        }
    }

    fn draw(&self, inputs: Vec<Arc<Picture>>, ground: &Ground<'_>) -> Option<Arc<Picture>> {
        let first = || inputs.first().cloned();
        let filter = match self.kind {
            EffectKind::Move => Filter::Move {
                back: back_of(self.numbers(8), ground)?,
                is_nearest: self.integer(0) == 0,
            },
            EffectKind::AlphaMask => Filter::Mask,
            EffectKind::Arithmetic => Filter::Arithmetic {
                factors: self.numbers(0),
                is_clamped: self.is_on(16),
            },
            EffectKind::Blend => Filter::Meet(Meeting::Blend(self.integer(0))),
            EffectKind::Composite => {
                let mode = Meeting::Composite(self.integer(0));
                return inputs
                    .into_iter()
                    .reduce(|below, above| Filter::Meet(mode).of(vec![below, above]));
            }
            EffectKind::Border => Filter::Border {
                modes: [self.integer(0), self.integer(4)],
                bounds: ground.covered,
            },
            EffectKind::ColorMatrix => Filter::Matrix {
                rows: self.numbers(0),
                is_multiplied: self.integer(80) == 2,
                is_clamped: self.is_on(84),
            },
            EffectKind::Contrast => Filter::Contrast {
                amount: self.number(0),
                is_clamped: self.is_on(4),
            },
            EffectKind::CrossFade => Filter::CrossFade(self.number(0)),
            EffectKind::Exposure => Filter::exposure(self.number(0)),
            EffectKind::Flood => {
                return Some(flood(self.numbers(0), ground.extent));
            }
            EffectKind::GammaTransfer => Filter::Curves {
                curve: Curve::Gamma([0, 12, 24, 36].map(|channel| {
                    let [amplitude, exponent, offset] = self.numbers(channel);
                    [amplitude, exponent, offset]
                })),
                is_off: [48, 49, 50, 51].map(|channel| self.is_on(channel)),
                is_clamped: self.is_on(52),
            },
            EffectKind::LinearTransfer => Filter::Curves {
                curve: Curve::Linear([0, 8, 16, 24].map(|channel| self.numbers(channel))),
                is_off: [32, 33, 34, 35].map(|channel| self.is_on(channel)),
                is_clamped: self.is_on(36),
            },
            EffectKind::Blur => {
                const HARD: u32 = 1;
                let bounds = if self.integer(8) == HARD {
                    overlap(ground.covered, [0.0, 0.0, 1.0, 1.0])
                } else {
                    [0.0, 0.0, 1.0, 1.0]
                };
                return Some(blurred(first()?, self.number(0) * ground.density, bounds));
            }
            EffectKind::Grayscale => Filter::grayscale(),
            EffectKind::Hue => Filter::hue(self.number(0)),
            EffectKind::Invert => Filter::invert(),
            EffectKind::LuminanceToAlpha => Filter::luminance_to_alpha(),
            EffectKind::Opacity => Filter::opacity(self.number(0)),
            EffectKind::Saturation => Filter::saturation(self.number(0)),
            EffectKind::Sepia => Filter::sepia(self.number(0)),
            EffectKind::Temperature => Filter::temperature(self.number(0), self.number(4)),
            EffectKind::Tint => {
                let [r, g, b, alpha] = self.numbers(0);
                Filter::times([r * alpha, g * alpha, b * alpha, alpha], self.is_on(16))
            }
            EffectKind::Noise => Filter::Noise {
                frequency: self.numbers(0),
                offset: self.numbers(8),
            },
            EffectKind::DistantDiffuse => self.light(self.sun(), 8, false, ground),
            EffectKind::DistantSpecular => self.light(self.sun(), 8, true, ground),
            EffectKind::PointDiffuse => self.light(self.lamp(), 12, false, ground),
            EffectKind::PointSpecular => self.light(self.lamp(), 12, true, ground),
            EffectKind::SpotDiffuse => self.light(self.spot(), 32, false, ground),
            EffectKind::SpotSpecular => self.light(self.spot(), 32, true, ground),
            EffectKind::SceneLighting => {
                tracing::debug!(kind = ?self.kind, "light of effect is not shown");
                return first();
            }
        };
        if matches!(filter, Filter::Noise { .. } | Filter::Light { .. }) {
            return Some(Picture::new(
                ground.extent,
                Contents::Filter(filter, Vec::new()),
            ));
        }
        Some(filter.of(inputs))
    }
}

pub(super) fn flood([r, g, b, alpha]: [f32; 4], extent: [u32; 2]) -> Arc<Picture> {
    let mut rows = [0.0; 20];
    rows[16..].copy_from_slice(&[r * alpha, g * alpha, b * alpha, alpha]);
    let filter = Filter::Matrix {
        rows,
        is_multiplied: true,
        is_clamped: true,
    };
    Picture::new(extent, Contents::Filter(filter, Vec::new()))
}

fn back_of(matrix: [f32; 6], ground: &Ground<'_>) -> Option<[f32; 6]> {
    let [left, top, ..] = ground.covered;
    let size = ground.size();
    let own = Way::flat([size[0], 0.0, 0.0, size[1], -left * size[0], -top * size[1]]);
    let way = own.then(Way::flat(matrix)).then(own.inverted()?);
    Some(way.inverted()?.flattened_at([0.5; 2]))
}
