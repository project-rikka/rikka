use glam::{Affine3A, Mat4, Quat, Vec3};
use rikka_model_core::{Instance, NodeId};

use super::air::air_at;
use super::{Environment, REFERENCE_GRAVITY, rotation_of};
use crate::rig::{ColliderShape, SpringLink, SpringRig, nearest_on_segment};

const WIND_RESPONSE: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
struct Tail {
    current: Vec3,
    previous: Vec3,
}

#[derive(Debug)]
pub(super) struct SpringDynamics {
    tails: Vec<Vec<Tail>>,
    interval: f32,
    worlds: Vec<Mat4>,
    motion: f32,
}

impl SpringDynamics {
    pub(super) fn new(rig: &SpringRig, rate: f32) -> SpringDynamics {
        SpringDynamics {
            tails: rig
                .chains
                .iter()
                .map(|chain| vec![Tail::default(); chain.links.len()])
                .collect(),
            interval: rate.recip(),
            worlds: Vec::new(),
            motion: 0.0,
        }
    }

    pub(super) fn motion(&self) -> f32 {
        self.motion
    }

    pub(super) fn reset(&mut self, rig: &SpringRig, instance: &Instance) {
        let transform = instance.transform();
        let animated = instance.animated_worlds();
        for (chain, tails) in rig.chains.iter().zip(&mut self.tails) {
            let to_center = affine_inverse(center_world(chain.center, transform, animated));
            for (link, tail) in chain.links.iter().zip(tails.iter_mut()) {
                let head = transform * world_of(animated, link.head);
                let point =
                    to_center.transform_point3(head.transform_point3(link.axis * link.length));
                *tail = Tail {
                    current: point,
                    previous: point,
                };
            }
        }
        self.motion = 0.0;
    }

    pub(super) fn step(
        &mut self,
        rig: &SpringRig,
        instance: &mut Instance,
        environment: &Environment<'_>,
    ) {
        let transform = instance.transform();
        let animated = instance.animated_worlds();
        self.worlds.clear();
        self.worlds
            .extend(animated.iter().map(|world| transform * *world));
        let dt = self.interval;
        let weight = environment.gravity.length() / REFERENCE_GRAVITY;
        let airflow = environment.wind.airflow_at(environment.clock);
        let mut motion: f32 = 0.0;
        for (chain, tails) in rig.chains.iter().zip(&mut self.tails) {
            let to_world = chain
                .center
                .and_then(|center| self.worlds.get(center.index()))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            let to_center = affine_inverse(to_world);
            for (link, tail) in chain.links.iter().zip(tails.iter_mut()) {
                let parent = link
                    .parent
                    .and_then(|parent| self.worlds.get(parent.index()))
                    .copied()
                    .unwrap_or(transform);
                let head = world_of(&self.worlds, link.head);
                let origin = head.w_axis.truncate();
                let scale = head.x_axis.truncate().length();
                let length = link.length * scale;
                let aim = rotation_of(parent) * link.rest_rotation;
                let current = to_world.transform_point3(tail.current);
                let previous = to_world.transform_point3(tail.previous);
                let inertia = (current - previous) * (1.0 - link.drag);
                let stiffness = aim * link.axis * (link.stiffness * dt);
                let blown = air_at(&airflow, environment.clock, current) * WIND_RESPONSE;
                let external = (link.gravity * weight + blown) * dt;
                let mut next = current + inertia + stiffness + external;
                next = origin + (next - origin).normalize_or(aim * link.axis) * length;
                for collider in &chain.colliders {
                    let Some(collider) = rig.colliders.get(*collider) else {
                        continue;
                    };
                    let frame = world_of(&self.worlds, collider.node);
                    if let Some(pushed) =
                        collide(collider.shape, frame, next, link.hit_radius * scale)
                    {
                        next = origin + (pushed - origin).normalize_or(aim * link.axis) * length;
                    }
                }
                motion = motion.max(next.distance(current) / dt);
                *tail = Tail {
                    current: to_center.transform_point3(next),
                    previous: to_center.transform_point3(current),
                };
                let toward = (aim.inverse() * (next - origin)).normalize_or(link.axis);
                let rotation = link.rest_rotation * Quat::from_rotation_arc(link.axis, toward);
                let local = local_of(animated, link);
                let (local_scale, _, local_translation) = local.to_scale_rotation_translation();
                let placed = parent
                    * Mat4::from_scale_rotation_translation(
                        local_scale,
                        rotation,
                        local_translation,
                    );
                place(&mut self.worlds, link, placed, animated);
            }
        }
        self.motion = motion;
        let unplace = affine_inverse(transform);
        instance.clear_driven();
        for chain in &rig.chains {
            for link in &chain.links {
                instance.set_driven(link.head, Some(unplace * world_of(&self.worlds, link.head)));
            }
        }
    }
}

fn place(worlds: &mut [Mat4], link: &SpringLink, world: Mat4, animated: &[Mat4]) {
    if let Some(slot) = worlds.get_mut(link.head.index()) {
        *slot = world;
    }
    for (node, parent) in &link.carried {
        let local = affine_inverse(world_of(animated, *parent)) * world_of(animated, *node);
        let above = world_of(worlds, *parent);
        if let Some(slot) = worlds.get_mut(node.index()) {
            *slot = above * local;
        }
    }
}

fn world_of(worlds: &[Mat4], node: NodeId) -> Mat4 {
    worlds.get(node.index()).copied().unwrap_or(Mat4::IDENTITY)
}

fn local_of(animated: &[Mat4], link: &SpringLink) -> Mat4 {
    let head = world_of(animated, link.head);
    match link.parent {
        Some(parent) => affine_inverse(world_of(animated, parent)) * head,
        None => head,
    }
}

fn affine_inverse(world: Mat4) -> Mat4 {
    Mat4::from(Affine3A::from_mat4(world).inverse())
}

fn center_world(center: Option<NodeId>, transform: Mat4, animated: &[Mat4]) -> Mat4 {
    center.map_or(Mat4::IDENTITY, |center| {
        transform * world_of(animated, center)
    })
}

fn collide(shape: ColliderShape, frame: Mat4, point: Vec3, hit: f32) -> Option<Vec3> {
    let scale = frame.x_axis.truncate().length();
    match shape {
        ColliderShape::Sphere { offset, radius } => {
            outside(frame.transform_point3(offset), point, radius * scale + hit)
        }
        ColliderShape::Capsule {
            offset,
            tail,
            radius,
        } => {
            let nearest = nearest_on_segment(
                frame.transform_point3(offset),
                frame.transform_point3(tail),
                point,
            );
            outside(nearest, point, radius * scale + hit)
        }
        ColliderShape::InsideSphere { offset, radius } => {
            inside(frame.transform_point3(offset), point, radius * scale - hit)
        }
        ColliderShape::InsideCapsule {
            offset,
            tail,
            radius,
        } => {
            let nearest = nearest_on_segment(
                frame.transform_point3(offset),
                frame.transform_point3(tail),
                point,
            );
            inside(nearest, point, radius * scale - hit)
        }
        ColliderShape::Plane { offset, normal } => {
            let origin = frame.transform_point3(offset);
            let normal = frame.transform_vector3(normal).normalize_or(Vec3::Y);
            let depth = (point - origin).dot(normal) - hit;
            (depth < 0.0).then(|| point - normal * depth)
        }
    }
}

fn outside(center: Vec3, point: Vec3, reach: f32) -> Option<Vec3> {
    let away = point - center;
    (away.length_squared() < reach * reach).then(|| center + away.normalize_or(Vec3::Y) * reach)
}

fn inside(center: Vec3, point: Vec3, reach: f32) -> Option<Vec3> {
    let away = point - center;
    let reach = reach.max(0.0);
    (away.length_squared() > reach * reach).then(|| center + away.normalize_or(Vec3::Y) * reach)
}
