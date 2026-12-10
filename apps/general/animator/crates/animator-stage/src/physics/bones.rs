use std::sync::Arc;

use animator_cast::FigureId;
use rikka_model::NodeId;
use rikka_physics::Tick;
use rikka_physics_bones::{BoneDynamics, Environment};
use rikka_physics_tailor::Wind;
use rustc_hash::FxHashMap;

use super::{GRAVITY, PhysicsError};
use crate::actor::Actor;

#[derive(Debug)]
struct Swinging {
    dynamics: BoneDynamics,
    held: Vec<NodeId>,
    fresh: bool,
}

#[derive(Debug, Default)]
pub(super) struct Bones {
    figures: FxHashMap<FigureId, Swinging>,
}

impl Bones {
    pub(super) fn is_empty(&self) -> bool {
        self.figures.is_empty()
    }

    pub(super) fn motion(&self) -> f32 {
        self.figures
            .values()
            .map(|swinging| swinging.dynamics.motion())
            .fold(0.0, f32::max)
    }

    pub(super) fn sync(&mut self, actors: &mut [Actor], rate: f32) -> Result<bool, PhysicsError> {
        let mut changed = false;
        for actor in actors.iter_mut() {
            let wanted = actor.simulates_bones();
            let current = self
                .figures
                .get(&actor.id)
                .is_some_and(|swinging| Arc::ptr_eq(swinging.dynamics.rig(), &actor.rig));
            if wanted && !current {
                let dynamics = BoneDynamics::new(Arc::clone(&actor.rig), rate)?;
                self.figures.insert(
                    actor.id,
                    Swinging {
                        dynamics,
                        held: Vec::new(),
                        fresh: true,
                    },
                );
                changed = true;
            } else if !wanted && self.figures.remove(&actor.id).is_some() {
                release(actor);
                changed = true;
            }
        }
        let before = self.figures.len();
        self.figures
            .retain(|id, _| actors.iter().any(|actor| actor.id == *id));
        Ok(changed || self.figures.len() != before)
    }

    pub(super) fn release(&mut self, actors: &mut [Actor]) {
        for actor in actors.iter_mut() {
            if self.figures.remove(&actor.id).is_some() {
                release(actor);
            }
        }
        self.figures.clear();
    }

    pub(super) fn advance(
        &mut self,
        actors: &mut [Actor],
        tick: Tick,
        seeking: bool,
        wind: Wind,
    ) -> Result<(), PhysicsError> {
        for actor in actors.iter_mut() {
            let Some(swinging) = self.figures.get_mut(&actor.id) else {
                continue;
            };
            if seeking || std::mem::take(&mut swinging.fresh) {
                swinging.dynamics.reset(&mut actor.instance)?;
                continue;
            }
            actor.physics_off_at(tick.time, &mut swinging.held);
            swinging.dynamics.step(
                &mut actor.instance,
                &Environment {
                    gravity: GRAVITY * actor.physics.gravity,
                    wind,
                    clock: tick.clock,
                    held: &swinging.held,
                },
            )?;
        }
        Ok(())
    }
}

fn release(actor: &mut Actor) {
    if actor.instance.is_driven() {
        actor.instance.clear_driven();
        actor.instance.refresh();
    }
}
