use glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Model, NodeId};
use rikka_vrm::{ExtendedColliders, ExtendedShape, Vrm, VrmVersion};

const LEGACY_TAIL: f32 = 0.07;
const SHORTEST_BONE: f32 = 1.0e-5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ColliderShape {
    Sphere {
        offset: Vec3,
        radius: f32,
    },
    Capsule {
        offset: Vec3,
        tail: Vec3,
        radius: f32,
    },
    InsideSphere {
        offset: Vec3,
        radius: f32,
    },
    InsideCapsule {
        offset: Vec3,
        tail: Vec3,
        radius: f32,
    },
    Plane {
        offset: Vec3,
        normal: Vec3,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SpringCollider {
    pub node: NodeId,
    pub shape: ColliderShape,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpringLink {
    pub head: NodeId,
    pub parent: Option<NodeId>,
    pub carried: Vec<(NodeId, NodeId)>,
    pub rest_rotation: Quat,
    pub axis: Vec3,
    pub length: f32,
    pub hit_radius: f32,
    pub stiffness: f32,
    pub gravity: Vec3,
    pub drag: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpringChain {
    pub links: Vec<SpringLink>,
    pub colliders: Vec<usize>,
    pub center: Option<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpringRig {
    pub chains: Vec<SpringChain>,
    pub colliders: Vec<SpringCollider>,
}

pub(super) fn rig(model: &Model, vrm: &Vrm, rest: &[Mat4]) -> SpringRig {
    let extended = model.extensions.get::<ExtendedColliders>();
    let springs = &vrm.spring_bone;
    let colliders = springs
        .colliders
        .iter()
        .enumerate()
        .map(|(index, collider)| SpringCollider {
            node: collider.node,
            shape: match extended.and_then(|extended| extended.shape_of(index)) {
                Some(shape) => extended_shape(*shape),
                None => plain_shape(collider.shape),
            },
        })
        .collect();
    let legacy = vrm.version == VrmVersion::Legacy;
    let world = |node: NodeId| rest.get(node.index()).copied().unwrap_or(Mat4::IDENTITY);
    let order = model.order();
    let mut rank = vec![None; model.nodes.len()];
    for (at, node) in order.iter().enumerate() {
        rank[node.index()] = Some(at);
    }
    let mut inside = vec![false; model.nodes.len()];
    let mut chains: Vec<SpringChain> = springs
        .springs
        .iter()
        .map(|spring| {
            let mut colliders: Vec<usize> = spring
                .collider_groups
                .iter()
                .filter_map(|group| springs.collider_groups.get(*group))
                .flat_map(|group| group.colliders.iter().copied())
                .filter(|collider| *collider < springs.colliders.len())
                .collect();
            colliders.sort_unstable();
            colliders.dedup();
            let links = spring
                .joints
                .iter()
                .enumerate()
                .filter_map(|(at, joint)| {
                    let head = world(joint.node);
                    let point = match spring.joints.get(at + 1) {
                        Some(next) => world(next.node).w_axis.truncate(),
                        None if legacy => {
                            let origin = head.w_axis.truncate();
                            let above = model
                                .node(joint.node)
                                .parent
                                .map_or(origin + Vec3::Y, |parent| world(parent).w_axis.truncate());
                            let along = (origin - above).normalize_or(Vec3::NEG_Y);
                            origin + along * LEGACY_TAIL
                        }
                        None => return None,
                    };
                    let local = head.inverse().transform_point3(point);
                    let length = local.length();
                    (length > SHORTEST_BONE).then(|| SpringLink {
                        head: joint.node,
                        parent: model.node(joint.node).parent,
                        carried: carried(model, &order, joint.node, &mut inside),
                        rest_rotation: model.node(joint.node).transform.rotation,
                        axis: local / length,
                        length,
                        hit_radius: joint.hit_radius,
                        stiffness: joint.stiffness,
                        gravity: joint.gravity_direction * joint.gravity_power,
                        drag: joint.drag.clamp(0.0, 1.0),
                    })
                })
                .collect();
            SpringChain {
                links,
                colliders,
                center: spring.center,
            }
        })
        .filter(|chain| !chain.links.is_empty())
        .collect();
    chains.sort_by_cached_key(|chain| rank[chain.links[0].head.index()]);
    SpringRig { chains, colliders }
}

fn carried(
    model: &Model,
    order: &[NodeId],
    head: NodeId,
    inside: &mut [bool],
) -> Vec<(NodeId, NodeId)> {
    inside.fill(false);
    inside[head.index()] = true;
    let mut carried = Vec::new();
    for &node in order {
        if let Some(parent) = model.node(node).parent
            && node != head
            && inside[parent.index()]
        {
            inside[node.index()] = true;
            carried.push((node, parent));
        }
    }
    carried
}

fn plain_shape(shape: rikka_vrm::ColliderShape) -> ColliderShape {
    match shape {
        rikka_vrm::ColliderShape::Sphere { offset, radius } => {
            ColliderShape::Sphere { offset, radius }
        }
        rikka_vrm::ColliderShape::Capsule {
            offset,
            radius,
            tail,
        } => ColliderShape::Capsule {
            offset,
            tail,
            radius,
        },
    }
}

fn extended_shape(shape: ExtendedShape) -> ColliderShape {
    match shape {
        ExtendedShape::Sphere {
            offset,
            radius,
            inside: false,
        } => ColliderShape::Sphere { offset, radius },
        ExtendedShape::Sphere {
            offset,
            radius,
            inside: true,
        } => ColliderShape::InsideSphere { offset, radius },
        ExtendedShape::Capsule {
            offset,
            radius,
            tail,
            inside: false,
        } => ColliderShape::Capsule {
            offset,
            tail,
            radius,
        },
        ExtendedShape::Capsule {
            offset,
            radius,
            tail,
            inside: true,
        } => ColliderShape::InsideCapsule {
            offset,
            tail,
            radius,
        },
        ExtendedShape::Plane { offset, normal } => ColliderShape::Plane {
            offset,
            normal: normal.normalize_or(Vec3::Y),
        },
    }
}
