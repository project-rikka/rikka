use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{
    Animation, Channel, Curve, HumanBone, Humanoid, Mesh, Model, ModelBuilder, Node, NodeId, Skin,
    Submesh, Track, Transform, Vertices,
};
use rikka_vrm::VrmAnimation;

const ARM_DROP: f32 = 0.7;

const ELBOW_BEND: f32 = 0.2;

const PALM_ROLL: f32 = 1.1;

const CURL: f32 = 0.25;

const SPLAY: f32 = 0.3;

const TIMES: [f32; 3] = [0.0, 0.5, 1.0];

const FINGERS: [(&str, [HumanBone; 3], f32); 4] = [
    (
        "Index",
        [
            HumanBone::LeftIndexProximal,
            HumanBone::LeftIndexIntermediate,
            HumanBone::LeftIndexDistal,
        ],
        0.022,
    ),
    (
        "Middle",
        [
            HumanBone::LeftMiddleProximal,
            HumanBone::LeftMiddleIntermediate,
            HumanBone::LeftMiddleDistal,
        ],
        0.006,
    ),
    (
        "Ring",
        [
            HumanBone::LeftRingProximal,
            HumanBone::LeftRingIntermediate,
            HumanBone::LeftRingDistal,
        ],
        -0.01,
    ),
    (
        "Little",
        [
            HumanBone::LeftLittleProximal,
            HumanBone::LeftLittleIntermediate,
            HumanBone::LeftLittleDistal,
        ],
        -0.024,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rolls {
    Natural,
    Twisted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attachments {
    Without,
    Hung,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hanging {
    Joint,
    Accessory,
    Dressed,
}

pub(crate) struct Figure {
    pub model: Model,
    pub bones: Vec<(HumanBone, NodeId)>,
}

impl Figure {
    pub(crate) fn named(&self, name: &str) -> NodeId {
        NodeId(
            self.model
                .nodes
                .iter()
                .position(|node| node.name == name)
                .expect("a named node") as u32,
        )
    }

    pub(crate) fn node(&self, bone: HumanBone) -> NodeId {
        self.bones
            .iter()
            .find(|(human, _)| *human == bone)
            .map(|(_, node)| *node)
            .expect("a mapped bone")
    }
}

struct Joint {
    name: String,
    bone: Option<HumanBone>,
    parent: Option<usize>,
    at: Vec3,
    hanging: Hanging,
}

#[derive(Default)]
struct Joints(Vec<Joint>);

impl Joints {
    fn add(
        &mut self,
        name: impl Into<String>,
        bone: Option<HumanBone>,
        parent: Option<usize>,
        at: Vec3,
    ) -> usize {
        self.0.push(Joint {
            name: name.into(),
            bone,
            parent,
            at,
            hanging: Hanging::Joint,
        });
        self.0.len() - 1
    }

    fn hang(&mut self, name: &str, parent: &str, offset: Vec3, hanging: Hanging) {
        let parent = self.find(parent);
        self.0.push(Joint {
            name: name.to_owned(),
            bone: None,
            parent: Some(parent),
            at: self.0[parent].at + offset,
            hanging,
        });
    }

    fn at(&self, name: &str) -> Vec3 {
        self.0[self.find(name)].at
    }

    fn find(&self, name: &str) -> usize {
        self.0
            .iter()
            .position(|joint| joint.name == name)
            .expect("a joint")
    }
}

pub(crate) fn a_pose(rolls: Rolls, attachments: Attachments) -> Figure {
    use HumanBone::*;
    let mut joints = Joints::default();
    let root = joints.add("Root", None, None, Vec3::ZERO);
    let hips = joints.add("Hips", Some(Hips), Some(root), Vec3::new(0.0, 1.0, 0.0));
    let spine = joints.add("Spine", Some(Spine), Some(hips), Vec3::new(0.0, 1.1, 0.0));
    let chest = joints.add("Chest", Some(Chest), Some(spine), Vec3::new(0.0, 1.3, 0.01));
    let neck = joints.add("Neck", Some(Neck), Some(chest), Vec3::new(0.0, 1.5, 0.0));
    let head = joints.add("Head", Some(Head), Some(neck), Vec3::new(0.0, 1.6, 0.01));
    joints.add("HeadTop", None, Some(head), Vec3::new(0.0, 1.8, 0.01));
    for (suffix, sign) in [("L", 1.0), ("R", -1.0)] {
        let place = |at: Vec3| Vec3::new(at.x * sign, at.y, at.z);
        let human = |bone: HumanBone| {
            Some(match sign > 0.0 {
                true => bone,
                false => bone.mirrored(),
            })
        };
        let add = |joints: &mut Joints, name: &str, bone, parent, at| {
            joints.add(
                format!("{name}{suffix}"),
                human(bone),
                Some(parent),
                place(at),
            )
        };

        let arm = Vec3::new(ARM_DROP.cos(), -ARM_DROP.sin(), 0.0);
        let forearm = (arm + ELBOW_BEND * Vec3::Z).normalize();
        let raised = Vec3::new(ARM_DROP.sin(), ARM_DROP.cos(), 0.0);
        let back = Quat::from_axis_angle(forearm, PALM_ROLL)
            * (raised - forearm * raised.dot(forearm)).normalize();
        let across = forearm.cross(back);

        let shoulder_at = Vec3::new(0.05, 1.45, 0.0);
        let upper_arm_at = Vec3::new(0.16, 1.45, 0.0);
        let lower_arm_at = upper_arm_at + arm * 0.27;
        let hand_at = lower_arm_at + forearm * 0.25;
        let shoulder = add(&mut joints, "Shoulder", LeftShoulder, chest, shoulder_at);
        let upper_arm = add(
            &mut joints,
            "UpperArm",
            LeftUpperArm,
            shoulder,
            upper_arm_at,
        );
        let lower_arm = add(
            &mut joints,
            "LowerArm",
            LeftLowerArm,
            upper_arm,
            lower_arm_at,
        );
        let hand = add(&mut joints, "Hand", LeftHand, lower_arm, hand_at);
        for (name, bones, spread) in FINGERS {
            let mut at = hand_at + forearm * 0.085 + across * spread;
            let mut parent = hand;
            for (joint, (bone, length)) in bones.into_iter().zip([0.04, 0.025, 0.02]).enumerate() {
                parent = add(&mut joints, &format!("{name}{joint}"), bone, parent, at);
                let bend = CURL * (joint + 1) as f32;
                at += (forearm * bend.cos() - back * bend.sin()) * length;
            }
            joints.add(format!("{name}Tip{suffix}"), None, Some(parent), place(at));
        }
        let thumb = (forearm * 0.6 + across * 0.75 - back * 0.3).normalize();
        let mut at = hand_at + forearm * 0.02 + across * 0.02 - back * 0.015;
        let mut parent = hand;
        for (joint, bone) in [LeftThumbMetacarpal, LeftThumbProximal, LeftThumbDistal]
            .into_iter()
            .enumerate()
        {
            parent = add(&mut joints, &format!("Thumb{joint}"), bone, parent, at);
            at += thumb * 0.03;
        }
        joints.add(format!("ThumbTip{suffix}"), None, Some(parent), place(at));

        let stride = Vec3::new(SPLAY.sin(), 0.0, SPLAY.cos());
        let foot_at = Vec3::new(0.13, 0.09, 0.0);
        let toes_at = foot_at + stride * 0.12 - Vec3::Y * 0.06;
        let upper_leg = add(
            &mut joints,
            "UpperLeg",
            LeftUpperLeg,
            hips,
            Vec3::new(0.1, 0.95, 0.0),
        );
        let lower_leg = add(
            &mut joints,
            "LowerLeg",
            LeftLowerLeg,
            upper_leg,
            Vec3::new(0.12, 0.52, 0.02),
        );
        let foot = add(&mut joints, "Foot", LeftFoot, lower_leg, foot_at);
        let toes = add(&mut joints, "Toes", LeftToes, foot, toes_at);
        joints.add(
            format!("ToeTip{suffix}"),
            None,
            Some(toes),
            place(toes_at + stride * 0.05),
        );
    }
    if attachments == Attachments::Hung {
        hang(&mut joints);
    }
    build(&joints, rolls, attachments)
}

fn hang(joints: &mut Joints) {
    let continued = (joints.at("Index2L") - joints.at("Index1L")).normalize();
    joints.hang("CharmL", "Index2L", continued * 0.1, Hanging::Accessory);
    joints.hang(
        "IndexHelperL",
        "Index2L",
        continued.any_orthonormal_vector() * 0.01,
        Hanging::Joint,
    );
    let stride = joints.at("ToesL") - joints.at("FootL");
    joints.hang(
        "AnkletL",
        "ToesL",
        Quat::from_rotation_y(0.2) * stride * 1.2,
        Hanging::Dressed,
    );
    joints.hang(
        "ToesHelperL",
        "ToesL",
        stride.normalize().any_orthonormal_vector() * 0.02,
        Hanging::Joint,
    );
    let forearm = joints.at("HandL") - joints.at("LowerArmL");
    joints.hang("BraceletL", "HandL", forearm * 0.5, Hanging::Accessory);
    joints.hang("FootHelperL", "FootL", Vec3::X * 0.03, Hanging::Joint);
}

fn charm(name: &str) -> Mesh {
    Mesh {
        vertices: Vertices {
            positions: vec![Vec3::ZERO, Vec3::X * 0.01, Vec3::Z * 0.01],
            ..Vertices::default()
        },
        indices: vec![0, 1, 2],
        submeshes: vec![Submesh {
            name: name.to_owned(),
            first_index: 0,
            index_count: 3,
            ..Submesh::default()
        }],
        ..Mesh::new(name)
    }
}

fn build(joints: &Joints, rolls: Rolls, attachments: Attachments) -> Figure {
    let rest: Vec<Quat> = joints
        .0
        .iter()
        .enumerate()
        .map(|(index, joint)| {
            if joint.parent.is_none() {
                return Quat::IDENTITY;
            }
            let child = joints.0.iter().find(|child| child.parent == Some(index));
            let aim = match child {
                Some(child) => child.at - joint.at,
                None => joint.at - joints.0[joint.parent.expect("a parent")].at,
            };
            let natural = Quat::from_rotation_arc(Vec3::Y, aim.normalize());
            match rolls {
                Rolls::Natural => natural,
                Rolls::Twisted => natural * Quat::from_rotation_y(0.9 + 0.61 * index as f32),
            }
        })
        .collect();

    let mut builder = ModelBuilder::new();
    let mut nodes: Vec<NodeId> = Vec::with_capacity(joints.0.len());
    let mut local: Vec<Quat> = Vec::with_capacity(joints.0.len());
    for (index, joint) in joints.0.iter().enumerate() {
        let (above, turned) = match joint.parent {
            Some(parent) => (joints.0[parent].at, rest[parent]),
            None => (Vec3::ZERO, Quat::IDENTITY),
        };
        let rotation = turned.inverse() * rest[index];
        let mut node = Node::new(joint.name.clone()).transform(Transform {
            translation: turned.inverse() * (joint.at - above),
            rotation,
            scale: Vec3::ONE,
        });
        node.parent = joint.parent.map(|parent| nodes[parent]);
        if joint.hanging == Hanging::Dressed {
            node = node.mesh(builder.add_mesh(charm(&joint.name)));
        }
        nodes.push(builder.add_node(node));
        local.push(rotation);
    }
    if attachments == Attachments::Hung {
        let skinned: Vec<NodeId> = joints
            .0
            .iter()
            .zip(&nodes)
            .filter(|(joint, _)| joint.hanging != Hanging::Accessory)
            .map(|(_, node)| *node)
            .collect();
        builder.add_skin(Skin {
            inverse_bind: vec![Mat4::IDENTITY; skinned.len()],
            joints: skinned,
            ..Skin::new("body")
        });
    }

    let turned = |name: &str, turns: [Quat; 3]| {
        let joint = joints.find(name);
        Channel {
            target: nodes[joint],
            track: Track::Rotation(Curve::linear(
                TIMES.to_vec(),
                turns.iter().map(|turn| local[joint] * *turn).collect(),
            )),
        }
    };
    let still = Quat::IDENTITY;
    let (x, y, z) = (
        Quat::from_rotation_x,
        Quat::from_rotation_y,
        Quat::from_rotation_z,
    );
    builder.add_animation(Animation {
        name: "reach".to_owned(),
        channels: vec![
            Channel {
                target: nodes[joints.find("Root")],
                track: Track::Translation(Curve::linear(
                    TIMES.to_vec(),
                    vec![
                        Vec3::ZERO,
                        Vec3::new(0.3, 0.0, 0.0),
                        Vec3::new(0.6, 0.0, 0.2),
                    ],
                )),
            },
            turned("Hips", [still, y(0.4), y(0.8)]),
            turned("UpperArmL", [still, x(0.5), z(0.4) * x(0.2)]),
            turned("LowerArmL", [still, y(0.9), y(-0.5)]),
            turned("HandL", [still, x(0.6), z(-0.4)]),
            turned("HandR", [still, z(0.5), x(-0.3)]),
            turned("Index0L", [still, x(0.7), x(0.2)]),
            turned("Thumb1L", [still, z(0.4), still]),
            turned("FootL", [still, x(0.5), z(0.3)]),
            turned("LowerLegR", [still, x(-0.8), still]),
            turned("ToesR", [still, x(0.4), still]),
        ],
    });

    let bones: Vec<(HumanBone, NodeId)> = joints
        .0
        .iter()
        .zip(&nodes)
        .filter_map(|(joint, node)| Some((joint.bone?, *node)))
        .collect();
    let mut humanoid = Humanoid::default();
    for (bone, node) in &bones {
        humanoid.set_bone(*bone, Some(*node));
    }
    builder.extend_with(VrmAnimation {
        humanoid,
        expressions: Vec::new(),
        look_at: None,
    });
    Figure {
        model: builder.finish().expect("a valid figure"),
        bones,
    }
}
