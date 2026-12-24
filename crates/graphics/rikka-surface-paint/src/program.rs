use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use glam::{Vec3, Vec4};
use rikka_rk3d::{
    ColorStop, ElementRef, Key, Outline, Paint, PaintBlend, PaintNode, PaintView, PatternForm,
    SurfaceMeasure,
};

use crate::canvas::Canvas;
use crate::error::{Error, Result};

pub(crate) const MOST_NODES: usize = 64;
const MOST_WATCHERS: usize = 32;
const NOTHING: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct Node {
    kind: u32,
    inputs: [u32; 3],
    first: u32,
    count: u32,
    flags: u32,
    picture: u32,
    values: [[f32; 4]; 6],
}

const _: () = assert!(size_of::<Node>() == 128);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Watcher {
    view: PaintView,
}

impl Watcher {
    pub(crate) fn from(&self, position: Vec3) -> (Vec3, f32) {
        let forward = self.view.turn * Vec3::Z;
        match self.view.distance {
            Some(distance) => {
                let away = self.view.center + forward * distance - position;
                (away.normalize_or(forward), away.length())
            }
            None => (forward, 100.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    pub(crate) picture: u32,
    pub(crate) extent: [u32; 2],
}

#[derive(Debug, Default)]
pub(crate) struct Program {
    pub(crate) nodes: Vec<Node>,
    pub(crate) data: Vec<[f32; 4]>,
    pub(crate) outputs: Vec<u32>,
    pub(crate) watchers: Vec<Watcher>,
}

impl Program {
    pub(crate) fn new(
        paint: &Paint,
        canvas: &Canvas,
        slots: &BTreeMap<ElementRef, Slot>,
    ) -> Result<Program> {
        let order = paint.order().map_err(Error::BrokenNode)?;
        if order.len() > MOST_NODES {
            return Err(Error::TooManyNodes {
                most: MOST_NODES,
                given: order.len(),
            });
        }
        let places: BTreeMap<&Key, u32> = order
            .iter()
            .enumerate()
            .map(|(place, key)| (*key, place as u32))
            .collect();
        let mut program = Program::default();
        for key in &order {
            let node = program.encode(&paint.nodes[*key], &places, canvas, slots);
            program.nodes.push(node);
        }
        if program.watchers.len() > MOST_WATCHERS {
            return Err(Error::TooMany {
                what: "projections that stop at the first surface",
                most: MOST_WATCHERS,
                given: program.watchers.len(),
            });
        }
        program.outputs = paint.outputs.values().map(|key| places[key]).collect();
        if program.data.is_empty() {
            program.data.push([0.0; 4]);
        }
        Ok(program)
    }

    fn encode(
        &mut self,
        node: &PaintNode,
        places: &BTreeMap<&Key, u32>,
        canvas: &Canvas,
        slots: &BTreeMap<ElementRef, Slot>,
    ) -> Node {
        let mut code = Node {
            inputs: [NOTHING; 3],
            ..Node::default()
        };
        let picture = |code: &mut Node, image: &ElementRef| {
            if let Some(slot) = slots.get(image) {
                code.picture = slot.picture;
                code.values[3] = [slot.extent[0] as f32, slot.extent[1] as f32, 0.0, 0.0];
            }
        };
        match node {
            PaintNode::Color { color } => code.values[0] = color.to_array(),
            PaintNode::Image { image, .. } => {
                code.kind = 1;
                picture(&mut code, image);
            }
            PaintNode::Projection {
                image,
                view,
                most_angle,
                hidden,
            } => {
                code.kind = 2;
                place_view(&mut code, view, *most_angle);
                picture(&mut code, image);
                if !hidden {
                    return code;
                }
                code.flags = 1u32.checked_shl(self.watchers.len() as u32).unwrap_or(0);
                self.watchers.push(Watcher { view: *view });
            }
            PaintNode::Shape {
                view,
                outline,
                line,
                softness,
                color,
                most_angle,
            } => {
                code.kind = 3;
                place_view(&mut code, view, *most_angle);
                code.values[2][3] = *softness;
                code.values[4] = color.to_array();
                code.values[5][2] = line.unwrap_or(0.0);
                match outline {
                    Outline::Ellipse {
                        center,
                        radii,
                        angle,
                    } => {
                        code.flags = 1;
                        code.values[3] = [center.x, center.y, radii.x, radii.y];
                        let (sin, cos) = angle.to_radians().sin_cos();
                        (code.values[5][0], code.values[5][1]) = (cos, sin);
                    }
                    Outline::Polygon { points, closed } => {
                        code.flags = if *closed { 2 } else { 0 };
                        self.list(
                            &mut code,
                            points.iter().map(|point| [point.x, point.y, 0.0, 0.0]),
                        );
                    }
                }
            }
            PaintNode::Stroke {
                points,
                closed,
                softness,
                color,
            } => {
                code.kind = 4;
                code.flags = u32::from(*closed);
                code.values[0] = color.to_array();
                code.values[1][0] = *softness;
                self.list(
                    &mut code,
                    points
                        .iter()
                        .map(|point| point.position.extend(point.width).to_array()),
                );
            }
            PaintNode::Gradient {
                from,
                to,
                round,
                stops,
            } => {
                code.kind = 5;
                code.flags = u32::from(*round);
                code.values[0] = from.extend(0.0).to_array();
                code.values[1] = to.extend(0.0).to_array();
                self.stops(&mut code, stops);
            }
            PaintNode::Noise {
                size,
                octaves,
                seed,
                stops,
            } => {
                code.kind = 6;
                code.flags = (*octaves).clamp(1, 12);
                code.picture = *seed;
                code.values[0] = size.extend(0.0).to_array();
                self.stops(&mut code, stops);
            }
            PaintNode::Pattern {
                form,
                origin,
                turn,
                spacing,
                share,
                softness,
                first,
                second,
                on_uv,
            } => {
                code.kind = 7;
                code.flags = match form {
                    PatternForm::Stripes => 0,
                    PatternForm::Checks => 1,
                    PatternForm::Dots => 2,
                } | u32::from(*on_uv) << 2;
                code.values[0] = origin.extend(0.0).to_array();
                code.values[1] = turn.to_array();
                code.values[2] = [spacing.x, spacing.y, *share, *softness];
                code.values[3] = first.to_array();
                code.values[4] = second.to_array();
            }
            PaintNode::Region { regions } => {
                code.kind = 8;
                code.flags = canvas
                    .regions
                    .iter()
                    .enumerate()
                    .filter(|(_, region)| regions.contains(*region))
                    .fold(0, |mask, (bit, _)| mask | 1 << bit);
            }
            PaintNode::Surface { by, stops } => {
                code.kind = 9;
                code.flags = match by {
                    SurfaceMeasure::Openness => 0,
                    SurfaceMeasure::Curvature => 1,
                    SurfaceMeasure::Facing { direction } => {
                        code.values[0] = direction.normalize_or_zero().extend(0.0).to_array();
                        2
                    }
                };
                self.stops(&mut code, stops);
            }
            PaintNode::Ramp { input, stops } => {
                code.kind = 10;
                code.inputs[0] = places[input];
                self.stops(&mut code, stops);
            }
            PaintNode::Adjust {
                input,
                hue,
                saturation,
                brightness,
                contrast,
                invert,
            } => {
                code.kind = 11;
                code.inputs[0] = places[input];
                code.flags = u32::from(*invert);
                code.values[0] = [*hue, *saturation, *brightness, *contrast];
            }
            PaintNode::Blend {
                base,
                top,
                mask,
                mode,
                opacity,
                hidden,
                ..
            } => {
                code.kind = 12;
                code.inputs = [
                    places[base],
                    places[top],
                    mask.as_ref().map_or(NOTHING, |mask| places[mask]),
                ];
                code.flags = blend(*mode);
                code.values[0][0] = match hidden {
                    true => 0.0,
                    false => *opacity,
                };
            }
        }
        code
    }

    fn list(&mut self, code: &mut Node, values: impl Iterator<Item = [f32; 4]>) {
        code.first = self.data.len() as u32;
        self.data.extend(values);
        code.count = self.data.len() as u32 - code.first;
    }

    fn stops(&mut self, code: &mut Node, stops: &[ColorStop]) {
        self.list(
            code,
            stops
                .iter()
                .flat_map(|stop| [Vec4::splat(stop.at), stop.color])
                .map(|value| value.to_array()),
        );
        code.count /= 2;
    }
}

fn place_view(code: &mut Node, view: &PaintView, most_angle: f32) {
    code.values[0] = view.center.extend(view.width).to_array();
    code.values[1] = view.turn.to_array();
    code.values[2] = [
        view.height,
        view.distance.unwrap_or(0.0),
        most_angle.to_radians().cos(),
        0.0,
    ];
}

fn blend(mode: PaintBlend) -> u32 {
    match mode {
        PaintBlend::Normal => 0,
        PaintBlend::Multiply => 1,
        PaintBlend::Screen => 2,
        PaintBlend::Overlay => 3,
        PaintBlend::Add => 4,
        PaintBlend::Subtract => 5,
        PaintBlend::Darken => 6,
        PaintBlend::Lighten => 7,
        PaintBlend::SoftLight => 8,
    }
}
