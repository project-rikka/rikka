use std::sync::Arc;

use animator_body::{Body, Faces, HumanPose, MorphAmounts, MorphWeights};
use animator_cast::{Posed, Poser, Skeleton, TakePlayback, gaze, settle};
use animator_motion::Take;
use rikka_model::glam::{Mat4, Vec3};
use rikka_model::mmd::{FRAMES_PER_SECOND, Pmx, Puppet};
use rikka_model::{Instance, Model, NodeId, Transform};
use rikka_model_gpu::HeadRest;

use crate::source::{FigureSource, PropSource};

pub(crate) struct Carried<'a> {
    pub(crate) name: &'a str,
    pub(crate) skeleton: &'a Skeleton,
    pub(crate) take: &'a Take,
}

pub(crate) struct Actor<'a> {
    pub(crate) model: &'a Arc<Model>,
    pub(crate) body: Option<&'a Body>,
    pub(crate) playback: Option<&'a TakePlayback>,
    pub(crate) head: Option<&'a HeadRest>,
    pub(crate) faces: &'a Faces,
    pub(crate) focused: bool,
    pub(crate) carried: Option<Carried<'a>>,
}

impl<'a> Actor<'a> {
    pub(crate) fn figure(figure: &'a FigureSource) -> Self {
        Self {
            model: &figure.model,
            body: figure.body.as_deref(),
            playback: figure
                .playback
                .as_deref()
                .filter(|_| !figure.take.is_still()),
            head: figure.head.as_ref(),
            faces: &figure.faces,
            focused: false,
            carried: Some(Carried {
                name: &figure.name,
                skeleton: &figure.skeleton,
                take: &figure.take,
            }),
        }
    }

    pub(crate) fn focused(self) -> Self {
        Self {
            focused: true,
            ..self
        }
    }

    pub(crate) fn prop(prop: &'a PropSource) -> Self {
        Self {
            model: &prop.model,
            body: None,
            playback: prop.playback.as_deref().filter(|_| !prop.take.is_still()),
            head: None,
            faces: &prop.faces,
            focused: false,
            carried: None,
        }
    }
}

pub(crate) struct Performance {
    pub(crate) finals: Vec<Vec<Transform>>,
    pub(crate) inputs: Vec<Vec<Transform>>,
    pub(crate) weights: Vec<Vec<Vec<f32>>>,
    pub(crate) morph_nodes: Vec<NodeId>,
    pub(crate) amounts: Vec<MorphAmounts>,
    pub(crate) humans: Vec<Option<HumanPose>>,
    pub(crate) reaching: Vec<Vec<bool>>,
    pub(crate) visible: Vec<bool>,
    pub(crate) focus: Vec<Vec3>,
    model: Arc<Model>,
    ik: Vec<usize>,
}

impl Performance {
    pub(crate) fn of(actor: &Actor<'_>, frames: usize) -> Self {
        Self::together(std::slice::from_ref(actor), frames)
            .pop()
            .expect("one actor performs once")
    }

    pub(crate) fn together(actors: &[Actor<'_>], frames: usize) -> Vec<Self> {
        for actor in actors {
            if let Some(motion_bake) = actor.playback.and_then(TakePlayback::motion_bake) {
                motion_bake.wait();
            }
        }
        let mut performances: Vec<Self> = actors
            .iter()
            .map(|actor| Self::empty(actor.model, frames))
            .collect();
        let mut instances: Vec<Instance> = actors
            .iter()
            .map(|actor| Instance::new(Arc::clone(actor.model)))
            .collect();
        for frame in 0..frames.max(1) {
            let frame = frame as f32;
            let posed: Vec<Option<Posed>> = actors
                .iter()
                .zip(&mut performances)
                .zip(&mut instances)
                .map(|((actor, performance), instance)| performance.perform(actor, instance, frame))
                .collect();
            let mut posers = Vec::new();
            for (actor, instance) in actors.iter().zip(&mut instances) {
                match &actor.carried {
                    Some(carried) => posers.push(Poser {
                        name: carried.name,
                        skeleton: carried.skeleton,
                        take: Some(carried.take),
                        instance,
                        moved: true,
                    }),
                    None => instance.refresh(),
                }
            }
            settle(&mut posers, frame);
            for (((actor, performance), instance), posed) in actors
                .iter()
                .zip(&mut performances)
                .zip(&instances)
                .zip(posed)
            {
                performance.capture(actor, instance, frame, posed);
            }
        }
        performances
    }

    fn empty(model: &Arc<Model>, frames: usize) -> Self {
        Self {
            finals: Vec::with_capacity(frames),
            inputs: Vec::with_capacity(frames),
            weights: Vec::with_capacity(frames),
            morph_nodes: morph_nodes(model),
            amounts: Vec::with_capacity(frames),
            humans: Vec::with_capacity(frames),
            reaching: Vec::with_capacity(frames),
            visible: Vec::with_capacity(frames),
            focus: Vec::with_capacity(frames),
            model: Arc::clone(model),
            ik: ik_bones(model),
        }
    }

    fn perform(&mut self, actor: &Actor<'_>, instance: &mut Instance, frame: f32) -> Option<Posed> {
        let time = frame / FRAMES_PER_SECOND;
        let unpinned = MorphWeights::default();
        let posed = actor
            .playback
            .map(|playback| playback.perform(actor.body, &unpinned, instance, time));
        if let (Some(body), Some(human)) =
            (actor.body, posed.as_ref().and_then(|posed| posed.human))
        {
            gaze(instance, body, &human);
        }
        self.inputs.push(
            (0..self.model.nodes.len())
                .map(|index| instance.pose().local(NodeId(index as u32)))
                .collect(),
        );
        let puppet = instance.rig_as::<Puppet>();
        let free = posed.is_none();
        self.reaching.push(
            self.ik
                .iter()
                .map(|bone| free || puppet.is_none_or(|puppet| puppet.is_reaching(*bone)))
                .collect(),
        );
        posed
    }

    fn capture(
        &mut self,
        actor: &Actor<'_>,
        instance: &Instance,
        frame: f32,
        posed: Option<Posed>,
    ) {
        let time = frame / FRAMES_PER_SECOND;
        let finals = locals(&self.model, instance.worlds());
        if let Some(inputs) = self.inputs.last_mut() {
            for (index, input) in inputs.iter_mut().enumerate() {
                if instance.pose().parent_world(NodeId(index as u32)).is_some() {
                    *input = finals[index];
                }
            }
        }
        self.finals.push(finals);
        self.weights.push(
            self.morph_nodes
                .iter()
                .map(|node| instance.morph_weights(*node).to_vec())
                .collect(),
        );
        let unpinned = MorphWeights::default();
        self.amounts.push(match actor.playback {
            Some(playback) => playback.morph_playback().amounts(time, &unpinned),
            None => actor.faces.amounts(),
        });
        if actor.focused {
            self.focus.push(match actor.head {
                Some(head) => head.place(instance).center,
                None => {
                    let bounds = instance.bounds();
                    (bounds.min + bounds.max) * 0.5
                }
            });
        }
        self.visible
            .push(posed.as_ref().is_none_or(|posed| posed.visible));
        self.humans.push(match (&posed, actor.body) {
            (Some(posed), _) => posed.human,
            (None, Some(body)) => Some(*body.rest_pose()),
            (None, None) => None,
        });
    }

    pub(crate) fn column<T: Clone>(rows: &[Vec<T>], index: usize) -> Vec<T> {
        rows.iter().map(|row| row[index].clone()).collect()
    }

    pub(crate) fn world(&self, frame: usize, node: NodeId) -> Mat4 {
        let locals = &self.finals[frame.min(self.finals.len() - 1)];
        let mut world = Mat4::IDENTITY;
        let mut at = Some(node);
        while let Some(current) = at {
            world = locals[current.index()].to_matrix() * world;
            at = self.model.node(current).parent;
        }
        world
    }
}

pub(crate) fn ik_bones(model: &Model) -> Vec<usize> {
    model
        .extensions
        .get::<Pmx>()
        .map(|pmx| {
            pmx.bones
                .iter()
                .enumerate()
                .filter(|(_, bone)| bone.ik.is_some())
                .map(|(index, _)| index)
                .collect()
        })
        .unwrap_or_default()
}

fn morph_nodes(model: &Model) -> Vec<NodeId> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            node.mesh
                .is_some_and(|mesh| !model.mesh(mesh).morph_targets.is_empty())
        })
        .map(|(index, _)| NodeId(index as u32))
        .collect()
}

pub(crate) fn locals(model: &Model, worlds: &[Mat4]) -> Vec<Transform> {
    model
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let world = worlds[index];
            Transform::from_matrix(match node.parent {
                Some(parent) => worlds[parent.index()].inverse() * world,
                None => world,
            })
        })
        .collect()
}
