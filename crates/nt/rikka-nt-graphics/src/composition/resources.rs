use rikka_nt_motion::{Kind, Outline, Quantity, Space};
use std::collections::HashMap;
use std::sync::Arc;

use rikka_nt_kernel::subsystem::{ObjectRef, SectionPart};
use rikka_sync::{Mutex, RwLock};

use super::animation::{self, Memory, Moment, Program};
use super::effects::Graph;
use super::picture::Kept;
use super::tracker::{self, Stand};

use kind::ResourceKind;

pub(super) mod kind {
    use rikka_nt_kernel::subsystem::windows_build;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(in crate::composition) struct ResourceKind(u32);

    macro_rules! kinds {
        ($($name:ident = $number:literal,)*) => {
            $(pub(in crate::composition) const $name: ResourceKind = ResourceKind($number);)*
        };
    }

    kinds! {
        ANIMATION = 2,
        CONTROLLER = 3,
        BACKDROP_BRUSH = 9,
        WALLPAPER_BRUSH = 15,
        BRIGHTNESS = 16,
        COLOR_BRUSH = 22,
        COLOR_MATRIX = 24,
        EFFECT_TEMPLATE = 28,
        COMPONENTS = 29,
        COMPONENTS_3D = 30,
        DYNAMIC_TEXTURE = 34,
        SURFACE_BITMAP = 41,
        CONTAINER_SHAPE = 44,
        WINDOW_PICTURE = 45,
        EFFECT_BRUSH = 55,
        EFFECT_GROUP = 56,
        ELLIPSE = 57,
        FORMULA = 58,
        GAUSSIAN_BLUR = 62,
        HUE = 81,
        TRACKER = 88,
        TRACKER_BONDS = 89,
        KEYFRAMES = 90,
        LAYER_VISUAL = 91,
        LINEAR_GRADIENT = 97,
        LINE = 100,
        HAND_TRANSFORM = 104,
        MASK_BRUSH = 105,
        MATRIX = 107,
        MATRIX_3D = 108,
        FORCES = 110,
        NINE_GRID_BRUSH = 111,
        PATH = 113,
        PRIMITIVE_COLOR = 115,
        PRIMITIVES = 116,
        PROPERTY_SET = 122,
        GEOMETRIC_CLIP = 123,
        RADIAL_GRADIENT = 124,
        RECTANGLE = 125,
        REDIRECT_VISUAL = 127,
        ROTATION = 134,
        ROTATION_3D = 135,
        SATURATION = 136,
        SCALE = 138,
        SCALE_3D = 139,
        SHAPE_VISUAL = 154,
        SKEW = 159,
        SPRITE_VISUAL = 164,
        SURFACE_BRUSH = 167,
        TRANSFORMS_3D = 172,
        TRANSFORMS = 173,
        TRANSLATION = 174,
        TRANSLATION_3D = 175,
        VISUAL = 180,
        VISUAL_SURFACE = 186,
        HOST_BACKDROP_BRUSH = 187,
        WINDOW_VISUAL = 188,
    }

    pub(in crate::composition) fn numbered(number: u32) -> ResourceKind {
        const FIRST_RENUMBERED: u16 = 26300;
        const GONE: u32 = 0;
        if windows_build() >= FIRST_RENUMBERED {
            return ResourceKind(number);
        }
        ResourceKind(match number {
            44 | 171 => GONE,
            45..=161 => number - 1,
            172.. => number - 2,
            _ => number,
        })
    }

    pub(in crate::composition) fn is_animation(kind: ResourceKind) -> bool {
        matches!(kind, KEYFRAMES | FORMULA | FORCES)
    }

    pub(in crate::composition) fn tells_properties(kind: ResourceKind) -> bool {
        !is_animation(kind) && !matches!(kind, LINEAR_GRADIENT | RADIAL_GRADIENT)
    }

    pub(in crate::composition) fn is_visual(kind: ResourceKind) -> bool {
        matches!(
            kind,
            VISUAL | SPRITE_VISUAL | LAYER_VISUAL | SHAPE_VISUAL | REDIRECT_VISUAL | WINDOW_VISUAL
        )
    }
}

pub(super) mod visual {
    pub(in crate::composition) const OFFSET_X: u32 = 1;
    pub(in crate::composition) const TRANSFORM: u32 = 4;
    pub(in crate::composition) const LEADER: u32 = 5;
    pub(in crate::composition) const EFFECT: u32 = 6;
    pub(in crate::composition) const CLIP: u32 = 7;
    pub(in crate::composition) const INTERPOLATION: u32 = 8;
    pub(in crate::composition) const EDGES: u32 = 9;
    pub(in crate::composition) const COMPOSITE_MODE: u32 = 10;
    pub(in crate::composition) const CONTENT: u32 = 11;
    pub(in crate::composition) const MATRIX: u32 = 12;
    pub(in crate::composition) const CLIP_AREA: u32 = 13;
    pub(in crate::composition) const BACK_FACE: u32 = 20;
    pub(in crate::composition) const WIDTH: u32 = 24;
    pub(in crate::composition) const OPACITY: u32 = 26;
    pub(in crate::composition) const OFFSET: u32 = 28;
    pub(in crate::composition) const SIZE: u32 = 29;
    pub(in crate::composition) const RELATIVE_OFFSET: u32 = 30;
    pub(in crate::composition) const RELATIVE_SIZE: u32 = 31;
    pub(in crate::composition) const RELATIVE_X: u32 = 32;
    pub(in crate::composition) const RELATIVE_WIDTH: u32 = 35;
    pub(in crate::composition) const IS_UNTOUCHABLE: u32 = 37;
    pub(in crate::composition) const IS_VISIBLE: u32 = 38;
    pub(in crate::composition) const OTHER_LEADER: u32 = 39;
    pub(in crate::composition) const OWN: u32 = 52;
    pub(in crate::composition) const SECOND_OWN: u32 = 53;
    pub(in crate::composition) const INPUT: u32 = u32::MAX;
}

pub(super) mod binding {
    pub(in crate::composition) const IS_BOUND: u32 = 1;
    pub(super) const TARGET: u32 = 2;
    pub(super) const PROPERTY: u32 = 3;
    pub(in crate::composition) const CHANNELS: u32 = 5;
    pub(in crate::composition) const IS_BROKEN: u32 = 6;
}

pub(super) fn target_of(animation: &Resource) -> Option<(Node, u32)> {
    let target = animation.reference(binding::TARGET)?.clone();
    let property = animation.integer(binding::PROPERTY)? as u32;
    Some((target, property))
}

pub(super) type Node = Arc<RwLock<Resource>>;

#[derive(Debug)]
pub(super) struct SharedNode(pub(super) Node);

#[derive(Clone, Debug)]
pub(super) enum Property {
    Integer(i64),
    Number(f32),
    Quantity(Quantity),
    Bytes(Vec<u8>),
    Reference(Node),
    References(Vec<Node>),
    Object(ObjectRef),
}

#[derive(Debug, Default)]
pub(super) struct Resource {
    pub(super) kind: ResourceKind,
    pub(super) properties: HashMap<u32, Property>,
    pub(super) told: u32,
    pub(super) children: Vec<Node>,
    pub(super) section: Option<SectionPart>,
    pub(super) object: Option<ObjectRef>,
    pub(super) made: i64,
    pub(super) animations: Vec<(u32, Node)>,
    pub(super) program: Program,
    pub(super) memory: Mutex<Memory>,
    pub(super) effects: Option<Graph>,
    pub(super) outline: Option<Box<Outline>>,
    pub(super) stand: Mutex<Stand>,
    pub(super) kept: Mutex<Vec<Kept>>,
}

const HAND_MATRIX: u32 = 5;

pub(super) fn elements(kind: ResourceKind, property: u32) -> Option<(u32, usize)> {
    match (kind, property) {
        (kind::RECTANGLE, 17) => Some((5, 4)),
        (kind::MATRIX, 7) => Some((1, 6)),
        (kind::MATRIX_3D, 17) => Some((1, 16)),
        (kind::COLOR_BRUSH | kind::PRIMITIVE_COLOR, 0) => Some((1, 4)),
        (kind::TRACKER, 23) => Some((24, 2)),
        (kind::TRACKER, 26) => Some((27, 2)),
        (kind, property) if kind::is_visual(kind) => match property {
            visual::OFFSET => Some((visual::OFFSET_X, 3)),
            visual::SIZE => Some((visual::WIDTH, 2)),
            visual::RELATIVE_OFFSET => Some((visual::RELATIVE_X, 3)),
            visual::RELATIVE_SIZE => Some((visual::RELATIVE_WIDTH, 2)),
            _ => None,
        },
        _ => None,
    }
}

fn usual(kind: ResourceKind, property: u32, parts: &mut [f32]) {
    let ones = |parts: &mut [f32]| parts.fill(1.0);
    match (kind, property) {
        (kind::COMPONENTS, 6) | (kind::COMPONENTS_3D, 8) => ones(parts),
        (kind::COMPONENTS_3D, 4) => parts.copy_from_slice(&[0.0, 0.0, 0.0, 1.0][..parts.len()]),
        (kind::COMPONENTS_3D, 7) => parts.copy_from_slice(&[0.0, 0.0, 1.0][..parts.len()]),
        (kind::COMPONENTS, 7) | (kind::MATRIX, 7) if parts.len() == 6 => {
            parts.copy_from_slice(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        }
        (kind::COMPONENTS_3D, 9) | (kind::MATRIX_3D, 17) => {
            for index in (0..parts.len()).step_by(5) {
                parts[index] = 1.0;
            }
        }
        (kind, visual::OPACITY) if kind::is_visual(kind) => ones(parts),
        _ => {}
    }
}

impl Resource {
    pub(super) fn node(kind: ResourceKind) -> Node {
        Node::new(RwLock::new(Self {
            kind,
            ..Self::default()
        }))
    }

    pub(super) fn plain_number(&self, property: u32) -> Option<f32> {
        match self.properties.get(&property) {
            Some(Property::Number(number)) => Some(*number),
            _ => None,
        }
    }

    pub(super) fn is_set(&self, property: u32) -> bool {
        let mut animated = self.animations.iter().map(|(bound, _)| *bound);
        self.properties.contains_key(&property) || animated.any(|bound| bound == property)
    }

    pub(super) fn integer(&self, property: u32) -> Option<i64> {
        match self.properties.get(&property) {
            Some(Property::Integer(value)) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn bytes(&self, property: u32) -> Option<&[u8]> {
        match self.properties.get(&property) {
            Some(Property::Bytes(bytes)) => Some(bytes),
            _ => None,
        }
    }

    pub(super) fn number(&self, property: u32, usual: f32, moment: &Moment) -> f32 {
        let [number] = self.parts(property, [usual], moment);
        number
    }

    pub(super) fn parts<const LEN: usize>(
        &self,
        property: u32,
        usual: [f32; LEN],
        moment: &Moment,
    ) -> [f32; LEN] {
        let mut parts = usual;
        self.fill(property, &mut parts, moment);
        parts
    }

    pub(super) fn usual_parts<const LEN: usize>(
        &self,
        property: u32,
        moment: &Moment,
    ) -> [f32; LEN] {
        let mut parts = [0.0; LEN];
        usual(self.kind, property, &mut parts);
        self.fill(property, &mut parts, moment);
        parts
    }

    pub(super) fn quantity(&self, property: u32, kind: Kind, moment: &Moment) -> Option<Quantity> {
        let mut parts = vec![0.0; kind.part_count()];
        usual(self.kind, property, &mut parts);
        self.fill(property, &mut parts, moment);
        Some(Quantity::new(kind, &parts))
    }

    pub(super) fn quantity_without_motion(
        &self,
        property: u32,
        len: usize,
        moment: &Moment,
    ) -> Quantity {
        let mut parts = vec![0.0; len];
        usual(self.kind, property, &mut parts);
        self.fill_plain(property, &mut parts, moment);
        Quantity::new(Kind::of_len(len), &parts)
    }

    fn fill(&self, property: u32, parts: &mut [f32], moment: &Moment) {
        self.fill_plain(property, parts, moment);
        if let Some((first, len)) = elements(self.kind, property) {
            for (element, part) in (first..).zip(parts.iter_mut().take(len)) {
                self.animate(element, std::slice::from_mut(part), moment);
            }
        }
        self.animate(property, parts, moment);
    }

    fn animate(&self, property: u32, parts: &mut [f32], moment: &Moment) {
        for (bound, animation) in &self.animations {
            if *bound == property {
                animation::animate(animation, parts, moment);
            }
        }
    }

    fn fill_plain(&self, property: u32, parts: &mut [f32], moment: &Moment) {
        if let Some((first, len)) = elements(self.kind, property) {
            for (element, part) in (first..).zip(parts.iter_mut().take(len)) {
                self.fill_plain(element, std::slice::from_mut(part), moment);
            }
            return;
        }
        if (self.kind, property) == (kind::HAND_TRANSFORM, HAND_MATRIX) {
            let matrix = self.moved_by_hand(moment).0;
            for (part, element) in parts.iter_mut().zip(matrix) {
                *part = element;
            }
            return;
        }
        if self.kind == kind::TRACKER && tracker::fill(self, property, parts) {
            return;
        }
        match self.properties.get(&property) {
            Some(Property::Number(number)) => parts[0] = *number,
            Some(Property::Quantity(quantity)) => {
                for (part, value) in parts.iter_mut().zip(quantity.parts()) {
                    *part = *value;
                }
            }
            Some(Property::Bytes(bytes)) => {
                let (numbers, _) = bytes.as_chunks();
                for (part, number) in parts.iter_mut().zip(numbers) {
                    *part = f32::from_le_bytes(*number);
                }
            }
            Some(Property::Reference(animation)) => {
                if let Some(value) = animation::number(&animation.read(), moment) {
                    parts[0] = value;
                }
            }
            _ => {}
        }
    }

    fn moved_by_hand(&self, moment: &Moment) -> Space {
        let scale = self.parts(3, [1.0; 3], moment);
        let center = self.parts(4, [0.0; 3], moment);
        let offset = self.parts(1, [0.0; 3], moment);
        Space::scaled(scale, center).then(&Space::offset(offset))
    }

    pub(super) fn numbers<const LEN: usize>(&self, property: u32) -> Option<[f32; LEN]> {
        let (chunks, _) = self.bytes(property)?.as_chunks();
        let numbers: Vec<f32> = chunks
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        numbers.first_chunk().copied()
    }

    pub(super) fn kind_of(&self, property: u32) -> Option<Kind> {
        let moved = self.animations.iter().find(|(bound, _)| *bound == property);
        if let Some(kind) = moved.and_then(|(_, animation)| animation::kind_of(&animation.read())) {
            return Some(kind);
        }
        if let Some((_, len)) = elements(self.kind, property) {
            return Some(Kind::of_len(len));
        }
        match self.properties.get(&property)? {
            Property::Integer(_) => Some(Kind::Boolean),
            Property::Number(_) | Property::Reference(_) => Some(Kind::Scalar),
            Property::Quantity(value) => Some(value.kind()),
            Property::Bytes(bytes) => Some(Kind::of_len(bytes.len() / size_of::<f32>())),
            Property::References(_) | Property::Object(_) => None,
        }
    }

    pub(super) fn tree(&self) -> Option<&Node> {
        match self.kind {
            kind::VISUAL | kind::REDIRECT_VISUAL => self.reference(visual::OWN),
            _ => None,
        }
    }

    pub(super) fn reference(&self, property: u32) -> Option<&Node> {
        match self.properties.get(&property) {
            Some(Property::Reference(resource)) => Some(resource),
            _ => None,
        }
    }

    pub(super) fn references(&self, property: u32) -> &[Node] {
        match self.properties.get(&property) {
            Some(Property::References(all)) => all,
            _ => &[],
        }
    }

    pub(super) fn is_shared(kind: ResourceKind, property: u32) -> bool {
        match kind {
            kind::ANIMATION => property <= 2,
            kind::KEYFRAMES => (11..=13).contains(&property),
            kind::FORMULA => (10..=14).contains(&property),
            kind::EFFECT_TEMPLATE => property <= 2,
            kind::PATH => (5..=7).contains(&property),
            _ => false,
        }
    }

    pub(super) fn read_shared(&mut self) {
        match self.kind {
            kind::EFFECT_TEMPLATE => {
                let bytes = self.shared_bytes(0, 1, 2);
                self.effects = bytes.and_then(|bytes| Graph::read(&bytes));
            }
            kind::PATH => {
                let bytes = self.shared_bytes(5, 6, 7);
                self.outline = bytes.map(|bytes| Box::new(Outline::read(&bytes)));
            }
            _ => {
                self.program = Program::of(self);
                tracing::trace!(kind = ?self.kind, program = ?self.program, "animation");
            }
        }
    }

    pub(super) fn shared_bytes(&self, section: u32, start: u32, len: u32) -> Option<Vec<u8>> {
        let integer = |property: u32| self.integer(property).map(|value| value as usize);
        let section = self.reference(section)?.read();
        let section = section.section.as_ref()?;
        section.bytes(integer(start).unwrap_or(0), integer(len)?)
    }
}
