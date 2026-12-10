mod air;
mod rigid;
mod springs;

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Instance, NodeId};
use rikka_physics_tailor::Wind;

use crate::error::{Error, Result};
use crate::rig::{BoneRig, Engine};
use rigid::RigidDynamics;
use springs::SpringDynamics;

const RATES: std::ops::RangeInclusive<f32> = 15.0..=480.0;

pub const REFERENCE_GRAVITY: f32 = 7.84;

#[derive(Clone, Copy, Debug)]
pub struct Environment<'a> {
    pub gravity: Vec3,
    pub wind: Wind,
    pub clock: f64,
    pub held: &'a [NodeId],
}

#[derive(Debug)]
enum Simulation {
    Idle,
    Rigid(Box<RigidDynamics>),
    Springs(SpringDynamics),
}

#[derive(Debug)]
pub struct BoneDynamics {
    rig: Arc<BoneRig>,
    simulation: Simulation,
}

impl BoneDynamics {
    pub fn new(rig: Arc<BoneRig>, rate: f32) -> Result<BoneDynamics> {
        if !RATES.contains(&rate) {
            return Err(Error::Rate(rate));
        }
        let simulation = match rig.engine() {
            Engine::Empty => Simulation::Idle,
            Engine::Rigid(rigid) => Simulation::Rigid(Box::new(RigidDynamics::new(rigid, rate)?)),
            Engine::Springs(springs) => Simulation::Springs(SpringDynamics::new(springs, rate)),
        };
        Ok(BoneDynamics { rig, simulation })
    }

    #[must_use]
    pub fn rig(&self) -> &Arc<BoneRig> {
        &self.rig
    }

    pub fn reset(&mut self, instance: &mut Instance) -> Result<()> {
        match (&mut self.simulation, self.rig.engine()) {
            (Simulation::Rigid(dynamics), _) => dynamics.reset(instance)?,
            (Simulation::Springs(dynamics), Engine::Springs(rig)) => dynamics.reset(rig, instance),
            _ => {}
        }
        instance.clear_driven();
        instance.refresh();
        Ok(())
    }

    pub fn step(&mut self, instance: &mut Instance, environment: &Environment<'_>) -> Result<()> {
        match (&mut self.simulation, self.rig.engine()) {
            (Simulation::Rigid(dynamics), _) => dynamics.step(instance, environment)?,
            (Simulation::Springs(dynamics), Engine::Springs(rig)) => {
                dynamics.step(rig, instance, environment);
            }
            _ => return Ok(()),
        }
        instance.refresh();
        Ok(())
    }

    #[must_use]
    pub fn motion(&self) -> f32 {
        match &self.simulation {
            Simulation::Idle => 0.0,
            Simulation::Rigid(dynamics) => dynamics.motion(),
            Simulation::Springs(dynamics) => dynamics.motion(),
        }
    }
}

fn rotation_of(world: Mat4) -> Quat {
    let (_, rotation, _) = world.to_scale_rotation_translation();
    rotation.normalize()
}
