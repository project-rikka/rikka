use std::any::Any;

use glam::Mat4;

use crate::model::Model;
use crate::node::NodeId;
use crate::tints::Tints;
use crate::transform::Transform;

#[derive(Debug)]
pub struct PoseState<'a> {
    pub order: &'a [NodeId],
    pub locals: &'a mut [Transform],
    pub parents: ParentWorlds<'a>,
    pub world: &'a mut [Mat4],
    pub weights: &'a mut [Vec<f32>],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParentWorlds<'a> {
    replaced: &'a [Option<Mat4>],
}

impl<'a> ParentWorlds<'a> {
    #[must_use]
    pub fn new(replaced: &'a [Option<Mat4>]) -> Self {
        Self { replaced }
    }

    #[must_use]
    pub fn above(self, model: &Model, node: NodeId, world: &[Mat4]) -> Mat4 {
        match self.replaced.get(node.index()).copied().flatten() {
            Some(replaced) => replaced,
            None => model.parent_world(node, world),
        }
    }

    pub fn place(self, model: &Model, node: NodeId, locals: &[Transform], world: &mut [Mat4]) {
        world[node.index()] = self.above(model, node, world) * locals[node.index()].to_matrix();
    }

    pub fn place_all(
        self,
        model: &Model,
        order: &[NodeId],
        locals: &[Transform],
        world: &mut [Mat4],
    ) {
        for &node in order {
            self.place(model, node, locals, world);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    BeforePhysics,
    AfterPhysics,
}

pub trait Rig: Any + Send + Sync + std::fmt::Debug {
    fn evaluate(&mut self, model: &Model, transform: Mat4, state: PoseState<'_>, phase: Phase);

    fn duplicate(&self) -> Box<dyn Rig>;

    fn tints(&self) -> Option<&Tints> {
        None
    }
}
