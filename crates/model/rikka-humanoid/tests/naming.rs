use rikka_humanoid::Anatomy;
use rikka_model_core::glam::Vec3;
use rikka_model_core::{HumanBone, Model, Node, NodeId, Transform};

const NAMES_PATH: &str = "crates/model/rikka-humanoid/tests/data/names.txt";

use HumanBone as B;

type Naming = Vec<(String, String)>;

struct Joint {
    role: &'static str,
    parent: Option<&'static str>,
    at: [f32; 3],
    bone: Option<HumanBone>,
}

const fn joint(
    role: &'static str,
    parent: Option<&'static str>,
    at: [f32; 3],
    bone: Option<HumanBone>,
) -> Joint {
    Joint {
        role,
        parent,
        at,
        bone,
    }
}

const LAYOUT: &[Joint] = &[
    joint("root", None, [0.0, 0.0, 0.0], None),
    joint("hips", Some("root"), [0.0, 1.0, 0.0], Some(B::Hips)),
    joint("pelvis", Some("hips"), [0.0, 0.98, 0.0], None),
    joint("spine", Some("hips"), [0.0, 1.1, 0.0], Some(B::Spine)),
    joint("chest", Some("spine"), [0.0, 1.25, 0.0], Some(B::Chest)),
    joint(
        "upper chest",
        Some("chest"),
        [0.0, 1.4, 0.0],
        Some(B::UpperChest),
    ),
    joint("neck", Some("upper chest"), [0.0, 1.5, 0.0], Some(B::Neck)),
    joint("head", Some("neck"), [0.0, 1.6, 0.0], Some(B::Head)),
    joint("head top", Some("head"), [0.0, 1.8, 0.0], None),
    joint(
        "left eye",
        Some("head"),
        [0.03, 1.68, 0.08],
        Some(B::LeftEye),
    ),
    joint(
        "right eye",
        Some("head"),
        [-0.03, 1.68, 0.08],
        Some(B::RightEye),
    ),
    joint(
        "left shoulder",
        Some("upper chest"),
        [0.05, 1.45, 0.0],
        Some(B::LeftShoulder),
    ),
    joint(
        "left upper arm",
        Some("left shoulder"),
        [0.15, 1.45, 0.0],
        Some(B::LeftUpperArm),
    ),
    joint(
        "left arm twist",
        Some("left upper arm"),
        [0.28, 1.45, 0.0],
        None,
    ),
    joint(
        "left lower arm",
        Some("left arm twist"),
        [0.42, 1.45, 0.0],
        Some(B::LeftLowerArm),
    ),
    joint(
        "left hand",
        Some("left lower arm"),
        [0.68, 1.45, 0.0],
        Some(B::LeftHand),
    ),
    joint(
        "left thumb 1",
        Some("left hand"),
        [0.70, 1.44, 0.03],
        Some(B::LeftThumbMetacarpal),
    ),
    joint(
        "left thumb 2",
        Some("left thumb 1"),
        [0.72, 1.44, 0.05],
        Some(B::LeftThumbProximal),
    ),
    joint(
        "left thumb 3",
        Some("left thumb 2"),
        [0.74, 1.44, 0.06],
        Some(B::LeftThumbDistal),
    ),
    joint(
        "left thumb 4",
        Some("left thumb 3"),
        [0.76, 1.44, 0.07],
        None,
    ),
    joint(
        "left index 1",
        Some("left hand"),
        [0.76, 1.45, 0.02],
        Some(B::LeftIndexProximal),
    ),
    joint(
        "left index 2",
        Some("left index 1"),
        [0.80, 1.45, 0.02],
        Some(B::LeftIndexIntermediate),
    ),
    joint(
        "left index 3",
        Some("left index 2"),
        [0.83, 1.45, 0.02],
        Some(B::LeftIndexDistal),
    ),
    joint(
        "left index 4",
        Some("left index 3"),
        [0.85, 1.45, 0.02],
        None,
    ),
    joint(
        "left little 1",
        Some("left hand"),
        [0.75, 1.45, -0.03],
        Some(B::LeftLittleProximal),
    ),
    joint(
        "left little 2",
        Some("left little 1"),
        [0.78, 1.45, -0.03],
        Some(B::LeftLittleIntermediate),
    ),
    joint(
        "left little 3",
        Some("left little 2"),
        [0.80, 1.45, -0.03],
        Some(B::LeftLittleDistal),
    ),
    joint(
        "right shoulder",
        Some("upper chest"),
        [-0.05, 1.45, 0.0],
        Some(B::RightShoulder),
    ),
    joint(
        "right upper arm",
        Some("right shoulder"),
        [-0.15, 1.45, 0.0],
        Some(B::RightUpperArm),
    ),
    joint(
        "right arm twist",
        Some("right upper arm"),
        [-0.28, 1.45, 0.0],
        None,
    ),
    joint(
        "right lower arm",
        Some("right arm twist"),
        [-0.42, 1.45, 0.0],
        Some(B::RightLowerArm),
    ),
    joint(
        "right hand",
        Some("right lower arm"),
        [-0.68, 1.45, 0.0],
        Some(B::RightHand),
    ),
    joint(
        "right index 1",
        Some("right hand"),
        [-0.76, 1.45, 0.02],
        Some(B::RightIndexProximal),
    ),
    joint(
        "right index 2",
        Some("right index 1"),
        [-0.80, 1.45, 0.02],
        Some(B::RightIndexIntermediate),
    ),
    joint(
        "right index 3",
        Some("right index 2"),
        [-0.83, 1.45, 0.02],
        Some(B::RightIndexDistal),
    ),
    joint(
        "left upper leg",
        Some("pelvis"),
        [0.1, 0.95, 0.0],
        Some(B::LeftUpperLeg),
    ),
    joint(
        "left lower leg",
        Some("left upper leg"),
        [0.1, 0.5, 0.0],
        Some(B::LeftLowerLeg),
    ),
    joint(
        "left foot",
        Some("left lower leg"),
        [0.1, 0.08, 0.0],
        Some(B::LeftFoot),
    ),
    joint(
        "left toes",
        Some("left foot"),
        [0.1, 0.0, 0.12],
        Some(B::LeftToes),
    ),
    joint("left toe end", Some("left toes"), [0.1, 0.0, 0.2], None),
    joint(
        "right upper leg",
        Some("pelvis"),
        [-0.1, 0.95, 0.0],
        Some(B::RightUpperLeg),
    ),
    joint(
        "right lower leg",
        Some("right upper leg"),
        [-0.1, 0.5, 0.0],
        Some(B::RightLowerLeg),
    ),
    joint(
        "right foot",
        Some("right lower leg"),
        [-0.1, 0.08, 0.0],
        Some(B::RightFoot),
    ),
    joint(
        "right toes",
        Some("right foot"),
        [-0.1, 0.0, 0.12],
        Some(B::RightToes),
    ),
];

fn conventions() -> Vec<(String, Naming)> {
    let mut conventions: Vec<(String, Naming)> = Vec::new();
    let text = std::fs::read_to_string(NAMES_PATH).expect("the naming conventions");
    for line in text.lines() {
        if let Some(header) = line.strip_prefix('[') {
            conventions.push((header.trim_end_matches(']').to_owned(), Vec::new()));
        } else if let Some((role, name)) = line.split_once('=') {
            let (_, naming) = conventions.last_mut().expect("a convention header");
            naming.push((role.to_owned(), name.to_owned()));
        }
    }
    conventions
}

fn skeleton(naming: &Naming) -> (Model, Vec<(HumanBone, NodeId)>) {
    let name = |role: &str| {
        naming
            .iter()
            .find(|(named, _)| named == role)
            .map(|(_, name)| name.as_str())
    };
    let mut model = Model::default();
    let mut placed: Vec<(&str, NodeId, Vec3)> = Vec::new();
    let mut expected = Vec::new();
    for joint in LAYOUT {
        let Some(named) = name(joint.role) else {
            continue;
        };
        let mut above = joint.parent;
        let parent = loop {
            match above {
                Some(role) if name(role).is_none() => {
                    above = LAYOUT
                        .iter()
                        .find(|candidate| candidate.role == role)
                        .and_then(|candidate| candidate.parent);
                }
                Some(role) => {
                    break placed
                        .iter()
                        .find(|(placed_role, _, _)| *placed_role == role)
                        .map(|(_, node, at)| (*node, *at));
                }
                None => break None,
            }
        };
        let at = Vec3::from(joint.at);
        let node = NodeId(model.nodes.len() as u32);
        let mut created = Node::new(named).transform(Transform::from_translation(
            at - parent.map_or(Vec3::ZERO, |(_, above)| above),
        ));
        created.parent = parent.map(|(node, _)| node);
        if let Some((parent, _)) = parent {
            model.nodes[parent.index()].children.push(node);
        }
        model.nodes.push(created);
        placed.push((joint.role, node, at));
        if let Some(bone) = joint.bone {
            expected.push((bone, node));
        }
    }
    (model, expected)
}

#[test]
fn rig_conventions_map_by_name() {
    for (convention, naming) in conventions() {
        let (model, expected) = skeleton(&naming);
        let anatomy = Anatomy::recognize(&model);
        let humanoid = anatomy.humanoid();
        assert_eq!(humanoid.missing().count(), 0, "{convention}: {humanoid:?}");
        for (bone, node) in expected {
            assert_eq!(
                humanoid
                    .bone(bone)
                    .map(|found| model.node(found).name.clone()),
                Some(model.node(node).name.clone()),
                "{convention}: {bone}"
            );
        }
        assert_eq!(
            humanoid.len(),
            LAYOUT
                .iter()
                .filter(|joint| joint.bone.is_some()
                    && naming.iter().any(|(role, _)| role == joint.role))
                .count(),
            "{convention}: {humanoid:?}"
        );
        assert!(
            anatomy.forward().z > 0.9,
            "{convention}: {:?}",
            anatomy.forward()
        );
    }
}

#[test]
fn unknown_names_leave_skeleton_unmapped() {
    let (_, naming) = conventions().remove(0);
    let (mut model, _) = skeleton(&naming);
    for (index, node) in model.nodes.iter_mut().enumerate() {
        node.name = format!("node {index}");
    }
    assert!(Anatomy::recognize(&model).humanoid().missing().count() > 0);
}

#[test]
fn standard_mmd_skeleton_maps_by_name() {
    let model = rikka_mmd::standard_skeleton();
    let anatomy = Anatomy::recognize(&model);
    let named = |bone: HumanBone| anatomy.node(bone).map(|node| model.node(node).name.clone());
    assert_eq!(anatomy.humanoid().missing().count(), 0);
    for (bone, name) in [
        (B::Hips, "腰"),
        (B::Spine, "上半身"),
        (B::Chest, "上半身2"),
        (B::Neck, "首"),
        (B::Head, "頭"),
        (B::LeftEye, "左目"),
        (B::LeftShoulder, "左肩"),
        (B::LeftUpperArm, "左腕"),
        (B::RightHand, "右手首"),
        (B::LeftThumbMetacarpal, "左親指０"),
        (B::RightLittleDistal, "右小指３"),
        (B::LeftUpperLeg, "左足"),
        (B::RightFoot, "右足首"),
    ] {
        assert_eq!(named(bone).as_deref(), Some(name), "{bone}");
    }
    let twist = anatomy
        .twist(B::LeftUpperArm)
        .map(|node| model.node(node).name.clone());
    assert_eq!(twist.as_deref(), Some("左腕捩"));
}
