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

#[must_use]
pub fn dependency_order(model: &Model, source: impl Fn(NodeId) -> Option<NodeId>) -> Vec<NodeId> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Open,
        Walking,
        Done,
    }

    let mut marks = vec![Mark::Open; model.nodes.len()];
    let mut order = Vec::with_capacity(model.nodes.len());
    let mut stack: Vec<(NodeId, bool)> = (0..model.nodes.len())
        .map(|index| (NodeId(index as u32), false))
        .rev()
        .collect();

    while let Some((node, revisited)) = stack.pop() {
        match (marks[node.index()], revisited) {
            (Mark::Done, _) => continue,
            (Mark::Walking, false) => continue,
            (_, true) => {
                marks[node.index()] = Mark::Done;
                order.push(node);
                continue;
            }
            (Mark::Open, false) => marks[node.index()] = Mark::Walking,
        }

        stack.push((node, true));
        let before = model.node(node).parent.into_iter().chain(source(node));
        for dependency in before {
            if marks[dependency.index()] == Mark::Open {
                stack.push((dependency, false));
            }
        }
    }
    order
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
