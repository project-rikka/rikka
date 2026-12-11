use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Instance, NodeId};
use rikka_physics_tailor::Airflow;
use rikka_physics_world::{
    Axis, AxisMotor, Body, BodyId, Capsule, Cuboid, D6, Filter, JointId, Material, Motion, Plane,
    ShapeDef, Sphere, Transform, World,
};

use super::Environment;
use super::air::air_at;
use crate::error::Result;
use crate::rig::{FLOOR_GROUP, PartMotion, PartShape, RigidRig, Span};

const SUBTICKS: u32 = 4;
const SUBSTEPS: u32 = 1;
const BULLET_ITERATIONS: f32 = 10.0;
const BULLET_SPRING_DAMPING: f32 = 1.0;
const FULL_DAMPING: f32 = 15.9;
const FLOOR_FRICTION: f32 = 0.5;
const WIND_RESPONSE: f32 = 0.6;
const SMALLEST_SIZE: f32 = 1.0e-3;

#[derive(Debug)]
struct Part {
    id: BodyId,
    node: Option<NodeId>,
    rest: Transform,
    offset: Transform,
    motion: PartMotion,
    mass: f32,
    last: Transform,
    next: Transform,
    held: bool,
}

impl Part {
    fn is_simulated(&self) -> bool {
        self.motion != PartMotion::Follow
    }

    fn target(&self, place: &Transform, animated: &[Mat4]) -> Transform {
        match self.node.and_then(|node| animated.get(node.index())) {
            Some(bone) => place.mul(&transform_of(*bone)).mul(&self.offset),
            None => place.mul(&self.rest),
        }
    }
}

#[derive(Debug)]
struct Spring {
    joint: JointId,
    bodies: (BodyId, BodyId),
    frames: (Transform, Transform),
    stiffness: [f32; 6],
}

#[derive(Debug)]
pub(super) struct RigidDynamics {
    world: World,
    parts: Vec<Part>,
    springs: Vec<Spring>,
    drivers: Vec<(NodeId, usize)>,
    drives: Vec<(NodeId, Mat4)>,
    angular_unit: f32,
    gravity: Vec3,
    motion: f32,
}

impl RigidDynamics {
    pub(super) fn new(rig: &RigidRig, rate: f32) -> Result<RigidDynamics> {
        let mut world = World::builder()
            .gravity(Vec3::ZERO)
            .tick_rate(rate.round() as u32 * SUBTICKS)
            .substeps(SUBSTEPS)
            .workers(1usize)
            .build()?;
        world.create_body(
            Body::fixed().shape(
                ShapeDef::new(Plane::up())
                    .filter(group_filter(FLOOR_GROUP, u16::MAX))
                    .material(friction(FLOOR_FRICTION, 0.0)),
            ),
        )?;
        let mut parts = Vec::with_capacity(rig.parts.len());
        for part in &rig.parts {
            let rest = Transform::new(part.position, part.rotation);
            let shape = ShapeDef::new(shape_of(part.shape))
                .filter(group_filter(part.group, part.mask))
                .material(friction(part.friction, part.restitution));
            let body = match part.motion {
                PartMotion::Follow => Body::kinematic(),
                PartMotion::Simulate | PartMotion::SimulateRotation => {
                    Body::dynamic().mass(part.mass).damping(
                        per_second(part.linear_damping),
                        per_second(part.angular_damping),
                    )
                }
            };
            let id = world.create_body(body.pose(rest).sleep(false).shape(shape))?;
            parts.push(Part {
                id,
                node: part.node,
                rest,
                offset: transform_of(part.offset),
                motion: part.motion,
                mass: part.mass,
                last: rest,
                next: rest,
                held: false,
            });
        }
        let mut springs = Vec::new();
        for joint in &rig.joints {
            let (one, two) = (&parts[joint.bodies.0], &parts[joint.bodies.1]);
            if !one.is_simulated() && !two.is_simulated() {
                continue;
            }
            let frame = Transform::new(joint.position, joint.rotation);
            let frames = (one.rest.inverse_mul(&frame), two.rest.inverse_mul(&frame));
            let mut stiffness = [
                joint.linear_spring.x,
                joint.linear_spring.y,
                joint.linear_spring.z,
                joint.angular_spring.x,
                joint.angular_spring.y,
                joint.angular_spring.z,
            ];
            let mut def = D6::new(one.id, two.id)
                .local_frames(frames.0, frames.1)
                .collide_connected(true);
            for (index, axis) in Axis::ALL.into_iter().enumerate() {
                let motion = match index < 3 {
                    true => linear_motion(joint.linear[index]),
                    false => angular_motion(joint.angular[index - 3]),
                };
                def = def.motion(axis, motion);
                match stiffness[index] > 0.0 && motion != Motion::Locked {
                    true => def = def.motor(axis, f32::MIN_POSITIVE),
                    false => stiffness[index] = 0.0,
                }
            }
            let id = world.create_joint(def)?;
            if stiffness.iter().any(|stiffness| *stiffness > 0.0) {
                springs.push(Spring {
                    joint: id,
                    bodies: (one.id, two.id),
                    frames,
                    stiffness,
                });
            }
        }
        let mut drivers: Vec<(NodeId, usize)> = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if let Some(node) = part.node.filter(|_| part.is_simulated())
                && !drivers.iter().any(|(driven, _)| *driven == node)
            {
                drivers.push((node, index));
            }
        }
        Ok(RigidDynamics {
            world,
            parts,
            springs,
            drives: Vec::with_capacity(drivers.len()),
            drivers,
            angular_unit: rig.length_unit * rig.length_unit,
            gravity: Vec3::ZERO,
            motion: 0.0,
        })
    }

    pub(super) fn motion(&self) -> f32 {
        self.motion
    }

    pub(super) fn reset(&mut self, instance: &Instance) -> Result<()> {
        let place = transform_of(instance.transform());
        let animated = instance.animated_worlds();
        for part in &mut self.parts {
            part.last = part.target(&place, animated);
            part.next = part.last;
            self.world.set_pose(part.id, part.last)?;
            if part.is_simulated() {
                self.world.set_linear_velocity(part.id, Vec3::ZERO)?;
                self.world.set_angular_velocity(part.id, Vec3::ZERO)?;
            }
        }
        self.motion = 0.0;
        Ok(())
    }

    pub(super) fn step(
        &mut self,
        instance: &mut Instance,
        environment: &Environment<'_>,
    ) -> Result<()> {
        if environment.gravity != self.gravity {
            self.world.set_gravity(environment.gravity)?;
            self.gravity = environment.gravity;
        }
        let place = transform_of(instance.transform());
        let animated = instance.animated_worlds();
        for part in &mut self.parts {
            part.next = part.target(&place, animated);
            part.held = part
                .node
                .is_some_and(|node| environment.held.contains(&node));
        }
        let subtick = f64::from(self.world.tick_rate()).recip();
        let airflow = environment.wind.airflow_at(environment.clock);
        for tick in 1..=SUBTICKS {
            self.follow(tick as f32 / SUBTICKS as f32)?;
            self.drive_springs()?;
            self.blow(&airflow, environment.clock)?;
            self.world.advance(subtick);
        }
        for part in &mut self.parts {
            part.last = part.next;
        }
        let unplace = place.inverse();
        self.drives.clear();
        for (node, index) in &self.drivers {
            let part = &self.parts[*index];
            if part.held {
                continue;
            }
            let pose = self.world.latest_pose(part.id)?;
            let mut bone = matrix_of(unplace.mul(&pose).mul(&part.offset.inverse()));
            if part.motion == PartMotion::SimulateRotation
                && let Some(animated) = animated.get(node.index())
            {
                bone.w_axis = animated.w_axis;
            }
            self.drives.push((*node, bone));
        }
        instance.clear_driven();
        for (node, bone) in &self.drives {
            instance.set_driven(*node, Some(*bone));
        }
        self.motion = self
            .parts
            .iter()
            .filter(|part| part.is_simulated())
            .map(|part| {
                self.world
                    .linear_velocity(part.id)
                    .map_or(0.0, |velocity| velocity.length())
            })
            .fold(0.0, f32::max);
        Ok(())
    }

    fn follow(&mut self, along: f32) -> Result<()> {
        let ticks_per_second = self.world.tick_rate() as f32;
        for part in &self.parts {
            let target = Transform::new(
                part.last.p.lerp(part.next.p, along),
                part.last.q.slerp(part.next.q, along).normalize(),
            );
            match part.motion {
                PartMotion::Follow => self.world.move_to(part.id, target)?,
                _ if part.held => {
                    let before = self.world.latest_pose(part.id)?;
                    self.world.set_pose(part.id, target)?;
                    self.world
                        .set_linear_velocity(part.id, (target.p - before.p) * ticks_per_second)?;
                    self.world.set_angular_velocity(
                        part.id,
                        turn_rate(before.q, target.q) * ticks_per_second,
                    )?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn drive_springs(&mut self) -> Result<()> {
        let rate = self.world.tick_rate() as f32 / SUBTICKS as f32;
        let gain = rate * BULLET_SPRING_DAMPING / BULLET_ITERATIONS;
        for spring in &self.springs {
            let one = self
                .world
                .latest_pose(spring.bodies.0)?
                .mul(&spring.frames.0);
            let two = self
                .world
                .latest_pose(spring.bodies.1)?
                .mul(&spring.frames.1);
            let relative = one.inverse_mul(&two);
            let [swing_x, swing_y, twist] = swing_twist(relative.q);
            let deltas = [
                relative.p.x,
                relative.p.y,
                relative.p.z,
                swing_x,
                swing_y,
                twist,
            ];
            let mut motors = [AxisMotor {
                axis: Axis::LinearX,
                velocity: 0.0,
                max_effort: 0.0,
            }; 6];
            let mut count = 0;
            for (index, axis) in Axis::ALL.into_iter().enumerate() {
                let stiffness = spring.stiffness[index];
                if stiffness <= 0.0 {
                    continue;
                }
                let force = stiffness * deltas[index];
                let unit = match index < 3 {
                    true => 1.0,
                    false => self.angular_unit,
                };
                motors[count] = AxisMotor {
                    axis,
                    velocity: -gain * force,
                    max_effort: force.abs() * unit,
                };
                count += 1;
            }
            self.world
                .set_joint_motors(spring.joint, &motors[..count])?;
        }
        Ok(())
    }

    fn blow(&mut self, airflow: &Airflow, clock: f64) -> Result<()> {
        if airflow.velocity == Vec3::ZERO {
            return Ok(());
        }
        for part in &self.parts {
            if !part.is_simulated() || part.held {
                continue;
            }
            let at = self.world.latest_pose(part.id)?.p;
            let air = air_at(airflow, clock, at);
            self.world
                .apply_force(part.id, air * (part.mass * WIND_RESPONSE), at)?;
        }
        Ok(())
    }
}

fn shape_of(shape: PartShape) -> rikka_physics_world::Shape {
    match shape {
        PartShape::Sphere { radius } => Sphere::new(radius.max(SMALLEST_SIZE)).into(),
        PartShape::Box { half_extents } => {
            Cuboid::new(half_extents.max(Vec3::splat(SMALLEST_SIZE))).into()
        }
        PartShape::Capsule {
            radius,
            half_height,
        } => Capsule::new(radius.max(SMALLEST_SIZE), half_height.max(0.0)).into(),
    }
}

fn group_filter(group: u8, mask: u16) -> Filter {
    Filter::default().category(1 << group).mask(u64::from(mask))
}

fn friction(friction: f32, restitution: f32) -> Material {
    let friction = friction.max(0.0);
    Material::default()
        .friction(friction * friction)
        .restitution(restitution.max(0.0))
}

fn per_second(damping: f32) -> f32 {
    match damping {
        damping if damping <= 0.0 => 0.0,
        damping if damping >= 1.0 => FULL_DAMPING,
        damping => (-(1.0 - damping).ln()).min(FULL_DAMPING),
    }
}

fn linear_motion(span: Span) -> Motion {
    motion_of(span.lower, span.upper)
}

fn angular_motion(span: Span) -> Motion {
    motion_of(normalized(span.lower), normalized(span.upper))
}

fn motion_of(lower: f32, upper: f32) -> Motion {
    match (lower, upper) {
        (lower, upper) if !lower.is_finite() || !upper.is_finite() || lower > upper => Motion::Free,
        (0.0, 0.0) => Motion::Locked,
        (lower, upper) => Motion::Limited { lower, upper },
    }
}

fn normalized(angle: f32) -> f32 {
    let wrapped = angle % TAU;
    match wrapped {
        wrapped if wrapped < -PI => wrapped + TAU,
        wrapped if wrapped > PI => wrapped - TAU,
        wrapped => wrapped,
    }
}

fn swing_twist(rotation: Quat) -> [f32; 3] {
    let rotation = match rotation.w < 0.0 {
        true => -rotation,
        false => rotation,
    };
    let twist = Quat::from_xyzw(0.0, 0.0, rotation.z, rotation.w);
    let twist = match twist.length() {
        length if length > f32::EPSILON => twist / length,
        _ => Quat::IDENTITY,
    };
    let swing = rotation * twist.inverse();
    [
        2.0 * swing.x.atan2(swing.w),
        2.0 * swing.y.atan2(swing.w),
        2.0 * rotation.z.atan2(rotation.w),
    ]
}

fn turn_rate(from: Quat, to: Quat) -> Vec3 {
    let (axis, angle) = (to * from.inverse()).normalize().to_axis_angle();
    let angle = match angle > PI {
        true => angle - TAU,
        false => angle,
    };
    axis * angle
}

fn transform_of(world: Mat4) -> Transform {
    let (_, rotation, translation) = world.to_scale_rotation_translation();
    Transform::new(translation, rotation.normalize())
}

fn matrix_of(transform: Transform) -> Mat4 {
    Mat4::from_rotation_translation(transform.q, transform.p)
}
