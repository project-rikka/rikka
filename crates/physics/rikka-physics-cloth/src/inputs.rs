use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use rikka_gpu::ComputeBuffer;
use rikka_model_core::{Instance, Model, NodeId};
use rikka_physics_tailor::{Fastening, Grab, Handling, Touch, Wind};

use crate::figure::FigureId;

static UNTOUCHED: Handling = Handling {
    grabs: Vec::new(),
    touches: Vec::new(),
    fastenings: Vec::new(),
};

#[must_use]
#[derive(Clone, Debug)]
pub struct Inputs {
    pub(crate) figures: Vec<(FigureId, Arc<Posture>)>,
    pub(crate) wind: Wind,
    pub(crate) reactions: Vec<(FigureId, NodeId, ComputeBuffer)>,
    pub(crate) handling: BTreeMap<FigureId, Handling>,
}

impl Default for Inputs {
    fn default() -> Self {
        Inputs {
            figures: Vec::new(),
            wind: Wind::CALM,
            reactions: Vec::new(),
            handling: BTreeMap::new(),
        }
    }
}

impl Inputs {
    pub fn new() -> Inputs {
        Inputs::default()
    }

    pub fn figure(mut self, figure: FigureId, instance: &Instance) -> Inputs {
        self.figures.retain(|(id, _)| *id != figure);
        self.figures.push((
            figure,
            Arc::new(Posture {
                model: Arc::clone(instance.model()),
                transform: instance.transform(),
                worlds: instance.worlds().to_vec(),
            }),
        ));
        self
    }

    pub fn reaction(mut self, figure: FigureId, node: NodeId, buffer: &ComputeBuffer) -> Inputs {
        self.reactions
            .retain(|(id, drawn, _)| (*id, *drawn) != (figure, node));
        self.reactions.push((figure, node, buffer.clone()));
        self
    }

    pub fn wind(mut self, wind: Wind) -> Inputs {
        self.wind = wind;
        self
    }

    pub fn handling(mut self, figure: FigureId, handling: Handling) -> Inputs {
        self.handling.insert(figure, handling);
        self
    }

    pub fn grab(mut self, figure: FigureId, grab: Grab) -> Inputs {
        let grabs = &mut self.handling.entry(figure).or_default().grabs;
        grabs.retain(|gripped| gripped.id != grab.id);
        grabs.push(grab);
        self
    }

    pub fn touch(mut self, figure: FigureId, touch: Touch) -> Inputs {
        let touches = &mut self.handling.entry(figure).or_default().touches;
        touches.retain(|other| other.arm != touch.arm);
        touches.push(touch);
        self
    }

    pub fn fasten(mut self, figure: FigureId, fastening: Fastening) -> Inputs {
        let fastenings = &mut self.handling.entry(figure).or_default().fastenings;
        fastenings.retain(|other| other.piece != fastening.piece);
        fastenings.push(fastening);
        self
    }

    pub(crate) fn posture(&self, figure: FigureId) -> Option<&Arc<Posture>> {
        self.figures
            .iter()
            .find(|(id, _)| *id == figure)
            .map(|(_, posture)| posture)
    }

    pub(crate) fn handling_of(&self, figure: FigureId) -> &Handling {
        self.handling.get(&figure).unwrap_or(&UNTOUCHED)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Posture {
    pub(crate) model: Arc<Model>,
    pub(crate) transform: Mat4,
    pub(crate) worlds: Vec<Mat4>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Joint {
    pub(crate) scale: Vec3,
    pub(crate) rotation: Quat,
    pub(crate) translation: Vec3,
}

impl Joint {
    pub(crate) fn from_matrix(matrix: Mat4) -> Joint {
        let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
        Joint {
            scale,
            rotation: rotation.normalize(),
            translation,
        }
    }

    pub(crate) fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub(crate) fn lerp(&self, other: &Joint, t: f32) -> Joint {
        Joint {
            scale: self.scale.lerp(other.scale, t),
            rotation: self.rotation.slerp(other.rotation, t).normalize(),
            translation: self.translation.lerp(other.translation, t),
        }
    }

    pub(crate) fn point(&self, local: Vec3) -> Vec3 {
        self.translation + self.rotation * (self.scale * local)
    }
}
