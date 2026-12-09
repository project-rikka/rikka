use std::sync::Arc;

use animator_cast::{carried_world, frame_in, time_of};
use animator_motion::{OutsideParent, ParentSubject};
use rikka_model::Instance;
use rikka_model::glam::Mat4;

use super::Stage;
use super::actor::Actor;
use super::pending::Local;
use super::physics::animate_actors;

pub struct Locator {
    actors: Vec<Actor>,
    posed: Option<u32>,
}

#[derive(Debug, PartialEq)]
struct HoldingQuery {
    revision: u64,
    frame: u32,
    figure: String,
    bone: String,
    parent: OutsideParent,
}

#[derive(Debug)]
pub(super) struct Holding {
    query: HoldingQuery,
    local: Option<Local>,
}

impl std::fmt::Debug for Locator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Locator")
            .field("actors", &self.actors.len())
            .finish()
    }
}

impl Locator {
    pub fn locate(&mut self, figure: &str, bone: &str, frame: u32) -> Option<Mat4> {
        self.pose(frame);
        self.actors
            .iter()
            .find(|actor| actor.name == figure)?
            .bone_world(bone)
    }

    fn holding_local(
        &mut self,
        figure: &str,
        bone: &str,
        parent: &OutsideParent,
        frame: u32,
    ) -> Option<Local> {
        self.pose(frame);
        let posers: Vec<_> = self
            .actors
            .iter_mut()
            .map(|actor| actor.poser(false))
            .collect();
        let at = posers.iter().position(|poser| poser.name == figure)?;
        let carrier = parent.anchor().and_then(|anchor| frame_in(&posers, anchor));
        let poser = &posers[at];
        let skeleton = poser.skeleton;
        let held = skeleton.named(bone)?.clone();
        let world = poser.instance.world(held.node);
        let above = match carried_world(skeleton, held.node, parent, carrier) {
            Some(replaced) => replaced,
            None => {
                let root = skeleton.roots().contains(&held.node);
                let rides = poser
                    .take
                    .map(|take| take.outside_parent_at(&ParentSubject::Root, frame as f32))
                    .and_then(OutsideParent::anchor)
                    .filter(|_| root);
                match rides {
                    Some(anchor) => frame_in(&posers, anchor)?,
                    None => poser
                        .instance
                        .model()
                        .parent_world(held.node, poser.instance.worlds()),
                }
            }
        };
        let (_, rotation, translation) = (above.inverse() * world).to_scale_rotation_translation();
        Some(Local {
            translation: translation - held.rest,
            rotation: (held.rest_rotation.inverse() * rotation).normalize(),
        })
    }

    fn pose(&mut self, frame: u32) {
        if self.posed == Some(frame) {
            return;
        }
        for actor in &mut self.actors {
            actor.rested = false;
        }
        animate_actors(&mut self.actors, time_of(frame));
        self.posed = Some(frame);
    }
}

impl Stage {
    pub fn holding_local(
        &mut self,
        figure: &str,
        bone: &str,
        parent: &OutsideParent,
        frame: u32,
    ) -> Option<Local> {
        let query = HoldingQuery {
            revision: self.posing_revision(),
            frame,
            figure: figure.to_owned(),
            bone: bone.to_owned(),
            parent: parent.clone(),
        };
        if let Some(holding) = &self.holding
            && holding.query == query
        {
            return holding.local;
        }
        let local = self.locator().holding_local(figure, bone, parent, frame);
        self.holding = Some(Holding { query, local });
        local
    }

    pub fn locator(&self) -> Locator {
        Locator {
            actors: self
                .scene
                .members
                .iter()
                .map(|member| Actor::cast(member.clone(), Instance::new(Arc::clone(&member.model))))
                .collect(),
            posed: None,
        }
    }
}
