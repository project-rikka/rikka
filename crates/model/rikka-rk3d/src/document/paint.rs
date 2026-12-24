use std::collections::{BTreeMap, BTreeSet};

use glam::{Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use super::TextureSlot;
use crate::digest::Digest;
use crate::key::Key;
use crate::reference::ElementRef;

/// How the images of a material were painted: nodes worked out for every texel of the surface
/// that shows the material. Colors are the values pixels hold, not linear light.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    /// The width and height of the images, in texels.
    pub size: u32,
    /// The UV map of the parts; their first one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv: Option<Key>,
    pub nodes: BTreeMap<Key, PaintNode>,
    /// The node each image shows.
    pub outputs: BTreeMap<TextureSlot, Key>,
    /// What the images were made from. When it no longer fits, they are out of date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baked: Option<Digest>,
}

/// One step of a painting. Every node answers a color with an opacity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PaintNode {
    Color {
        color: Vec4,
    },
    /// An image laid through the UV map.
    Image {
        image: ElementRef,
        /// Stays where it is on the surface when the UV map changes, as what is drawn by hand
        /// does. Whoever changes the map moves its pixels.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follows: bool,
    },
    /// An image thrown onto the surface from a view, clear where the surface looks away.
    Projection {
        image: ElementRef,
        view: PaintView,
        /// The most degrees the surface may turn away.
        most_angle: f32,
        /// Only reaches the surface that the view sees first.
        hidden: bool,
    },
    /// A flat drawing thrown onto the surface from a view.
    Shape {
        view: PaintView,
        outline: Outline,
        /// Draws a line of this width along the outline instead of filling it, in metres.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<f32>,
        softness: f32,
        color: Vec4,
        most_angle: f32,
    },
    /// A line that runs over the surface.
    Stroke {
        points: Vec<StrokePoint>,
        closed: bool,
        softness: f32,
        color: Vec4,
    },
    /// Colors between two points in space.
    Gradient {
        from: Vec3,
        to: Vec3,
        /// Runs outwards from `from` as a ball instead of straight on.
        round: bool,
        stops: Vec<ColorStop>,
    },
    Noise {
        /// The size of its patches along x, y and z, in metres.
        size: Vec3,
        octaves: u32,
        seed: u32,
        stops: Vec<ColorStop>,
    },
    Pattern {
        form: PatternForm,
        origin: Vec3,
        turn: Quat,
        /// The distance from one repeat to the next, in metres.
        spacing: Vec2,
        /// How much of a repeat the second color takes.
        share: f32,
        softness: f32,
        first: Vec4,
        second: Vec4,
        /// Follows the UV map, with spacing as its share, instead of space.
        on_uv: bool,
    },
    /// White on the regions with these keys, in whichever parts show the material, and clear
    /// elsewhere.
    Region {
        regions: BTreeSet<Key>,
    },
    /// Colors by the form of the surface.
    Surface {
        by: SurfaceMeasure,
        stops: Vec<ColorStop>,
    },
    /// Colors by the brightness of another node.
    Ramp {
        input: Key,
        stops: Vec<ColorStop>,
    },
    Adjust {
        input: Key,
        /// In degrees.
        hue: f32,
        saturation: f32,
        brightness: f32,
        contrast: f32,
        invert: bool,
    },
    Blend {
        base: Key,
        top: Key,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mask: Option<Key>,
        mode: PaintBlend,
        opacity: f32,
        /// What people call the layer.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        /// Leaves the base as it is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hidden: bool,
    },
}

/// A view that looks along the negative z of its turn. Width and height are what it shows at
/// `distance`, in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintView {
    /// The middle of what the view shows.
    pub center: Vec3,
    pub turn: Quat,
    pub width: f32,
    pub height: f32,
    /// How far the eye is from the middle. Lines of sight are parallel without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
}

/// A form in the plane of a view, in metres from its middle, y up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Outline {
    Ellipse {
        center: Vec2,
        radii: Vec2,
        /// In degrees.
        angle: f32,
    },
    Polygon {
        points: Vec<Vec2>,
        closed: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrokePoint {
    pub position: Vec3,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorStop {
    pub at: f32,
    pub color: Vec4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatternForm {
    Stripes,
    Checks,
    Dots,
}

/// What a surface node reads, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "measure", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SurfaceMeasure {
    /// How open the surface lies: 0 in deep folds, 1 in the open.
    Openness,
    /// 0 in creases, 0.5 where it is flat, 1 on edges.
    Curvature,
    /// How far it looks towards a direction: 0 away from it, 1 along it.
    Facing { direction: Vec3 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaintBlend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Subtract,
    Darken,
    Lighten,
    SoftLight,
}

impl PaintNode {
    /// The nodes this one reads.
    pub fn inputs(&self) -> impl Iterator<Item = &Key> {
        let (first, second, third) = match self {
            PaintNode::Ramp { input, .. } | PaintNode::Adjust { input, .. } => {
                (Some(input), None, None)
            }
            PaintNode::Blend {
                base, top, mask, ..
            } => (Some(base), Some(top), mask.as_ref()),
            _ => (None, None, None),
        };
        [first, second, third].into_iter().flatten()
    }

    #[must_use]
    pub fn image(&self) -> Option<&ElementRef> {
        match self {
            PaintNode::Image { image, .. } | PaintNode::Projection { image, .. } => Some(image),
            _ => None,
        }
    }

    pub(crate) fn image_mut(&mut self) -> Option<&mut ElementRef> {
        match self {
            PaintNode::Image { image, .. } | PaintNode::Projection { image, .. } => Some(image),
            _ => None,
        }
    }
}

impl Paint {
    /// The nodes the outputs need, each after the nodes it reads. Answers the key of a node
    /// that is missing or reads itself, however far around.
    pub fn order(&self) -> Result<Vec<&Key>, Key> {
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            Open,
            Done,
        }
        let mut states: BTreeMap<&Key, State> = BTreeMap::new();
        let mut order = Vec::new();
        for output in self.outputs.values() {
            let mut waiting = vec![(output, false)];
            while let Some((key, is_leaving)) = waiting.pop() {
                if is_leaving {
                    states.insert(key, State::Done);
                    order.push(key);
                    continue;
                }
                match states.get(key) {
                    Some(State::Done) => continue,
                    Some(State::Open) => return Err(key.clone()),
                    None => {}
                }
                let node = self.nodes.get(key).ok_or_else(|| key.clone())?;
                states.insert(key, State::Open);
                waiting.push((key, true));
                waiting.extend(node.inputs().map(|input| (input, false)));
            }
        }
        Ok(order)
    }
}
