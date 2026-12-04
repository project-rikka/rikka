mod figure;

use std::sync::Arc;

use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{
    Animation, Channel, Curve, Error, Export, Exported, HumanBone, Humanoid, Import, Model,
    ModelBuilder, Node, NodeId, Pose, Registry, Requirement, Track, Transform, Warning,
};
use rikka_vrm::{
    AnimatedExpression, AnimatedLookAt, ExpressionName, ExpressionPreset, VrmAnimation,
    VrmAnimationExporter, VrmAnimationImporter,
};

use crate::support::document;
use figure::{Attachments, Figure, Rolls, a_pose};

const ARM_DROP: f32 = 0.7;

const TIMES: [f32; 3] = [0.0, 0.5, 1.0];

const CHECKED: [f32; 5] = [0.0, 1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0];

const NEAR: f32 = 2e-3;

const TURN: f32 = 5e-3;

const SQUARE: f32 = 1e-3;

const SAME: f32 = 1e-4;

const GAZE_YAW: f32 = 0.3;

struct Dancer {
    model: Model,
    bones: Vec<(HumanBone, NodeId)>,
}

fn add(
    builder: &mut ModelBuilder,
    name: &str,
    parent: Option<NodeId>,
    at: Vec3,
    turn: Quat,
) -> NodeId {
    let mut node = Node::new(name).transform(Transform {
        translation: at,
        rotation: turn,
        scale: Vec3::ONE,
    });
    node.parent = parent;
    builder.add_node(node)
}

fn keyed<T>(target: NodeId, values: [T; 3], track: fn(Curve<T>) -> Track) -> Channel
where
    T: rikka_model_core::Interpolate,
{
    Channel {
        target,
        track: track(Curve::linear(TIMES.to_vec(), values.to_vec())),
    }
}

fn dancer() -> Dancer {
    use HumanBone::*;
    let mut builder = ModelBuilder::new();
    let b = &mut builder;
    let still = Quat::IDENTITY;
    let root = add(b, "Root", None, Vec3::ZERO, still);
    let hips = add(b, "Hips", Some(root), Vec3::new(0.0, 1.0, 0.0), still);
    let spine = add(
        b,
        "Spine",
        Some(hips),
        Vec3::new(0.0, 0.1, 0.0),
        Quat::from_rotation_x(0.2),
    );
    let head = add(
        b,
        "Head",
        Some(spine),
        Vec3::new(0.0, 0.45, 0.0),
        Quat::from_rotation_x(-0.2),
    );
    let left_eye = add(b, "EyeL", Some(head), Vec3::new(0.03, 0.08, 0.08), still);
    let right_eye = add(b, "EyeR", Some(head), Vec3::new(-0.03, 0.08, 0.08), still);
    let hair = add(b, "Hair", Some(head), Vec3::new(0.0, 0.1, -0.05), still);
    let mut bones = vec![
        (Hips, hips),
        (Spine, spine),
        (Head, head),
        (LeftEye, left_eye),
        (RightEye, right_eye),
    ];
    for (side, sign) in [("L", 1.0), ("R", -1.0)] {
        let x = |value: f32| value * sign;
        let upper_leg = add(
            b,
            &format!("UpperLeg{side}"),
            Some(hips),
            Vec3::new(x(0.1), -0.05, 0.0),
            still,
        );
        let lower_leg = add(
            b,
            &format!("LowerLeg{side}"),
            Some(upper_leg),
            Vec3::new(0.0, -0.45, 0.0),
            still,
        );
        let foot = add(
            b,
            &format!("Foot{side}"),
            Some(lower_leg),
            Vec3::new(0.0, -0.42, 0.0),
            still,
        );
        let upper_arm = add(
            b,
            &format!("UpperArm{side}"),
            Some(spine),
            Vec3::new(x(0.15), 0.35, 0.0),
            Quat::from_rotation_z(-ARM_DROP * sign),
        );
        let lower_arm = add(
            b,
            &format!("LowerArm{side}"),
            Some(upper_arm),
            Vec3::new(x(0.27), 0.0, 0.0),
            still,
        );
        let hand = add(
            b,
            &format!("Hand{side}"),
            Some(lower_arm),
            Vec3::new(x(0.26), 0.0, 0.0),
            still,
        );
        let named = match side {
            "L" => [
                LeftUpperLeg,
                LeftLowerLeg,
                LeftFoot,
                LeftUpperArm,
                LeftLowerArm,
                LeftHand,
            ],
            _ => [
                RightUpperLeg,
                RightLowerLeg,
                RightFoot,
                RightUpperArm,
                RightLowerArm,
                RightHand,
            ],
        };
        bones.extend(
            named
                .into_iter()
                .zip([upper_leg, lower_leg, foot, upper_arm, lower_arm, hand]),
        );
    }
    let happy = add(b, "happy", None, Vec3::ZERO, still);
    let smirk = add(b, "smirk", None, Vec3::ZERO, still);
    let gaze = add(b, "gaze", None, Vec3::ZERO, still);

    let left_arm = bones
        .iter()
        .find(|(bone, _)| *bone == LeftUpperArm)
        .expect("an arm")
        .1;
    let left_forearm = bones
        .iter()
        .find(|(bone, _)| *bone == LeftLowerArm)
        .expect("a forearm")
        .1;
    let drop = Quat::from_rotation_z(-ARM_DROP);
    builder.add_animation(Animation {
        name: "dance".to_owned(),
        channels: vec![
            keyed(
                root,
                [
                    Vec3::ZERO,
                    Vec3::new(0.5, 0.0, 0.0),
                    Vec3::new(1.0, 0.0, 0.2),
                ],
                Track::Translation,
            ),
            keyed(
                hips,
                [
                    still,
                    Quat::from_rotation_y(0.5),
                    Quat::from_rotation_y(1.0),
                ],
                Track::Rotation,
            ),
            keyed(
                spine,
                [
                    Quat::from_rotation_x(0.2),
                    Quat::from_rotation_x(0.2) * Quat::from_rotation_z(0.3),
                    Quat::from_rotation_x(0.2),
                ],
                Track::Rotation,
            ),
            keyed(
                left_arm,
                [
                    drop,
                    Quat::from_rotation_z(-0.2),
                    drop * Quat::from_rotation_x(0.5),
                ],
                Track::Rotation,
            ),
            keyed(
                left_forearm,
                [still, Quat::from_rotation_y(0.8), still],
                Track::Rotation,
            ),
            keyed(
                left_eye,
                [still, Quat::from_rotation_y(0.2), still],
                Track::Rotation,
            ),
            keyed(
                hair,
                [still, Quat::from_rotation_x(0.4), still],
                Track::Rotation,
            ),
            keyed(
                happy,
                [
                    Vec3::ZERO,
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(0.5, 0.0, 0.0),
                ],
                Track::Translation,
            ),
            keyed(
                gaze,
                [
                    still,
                    Quat::from_rotation_y(GAZE_YAW),
                    Quat::from_rotation_x(0.1),
                ],
                Track::Rotation,
            ),
        ],
    });

    let mut humanoid = Humanoid::default();
    for (bone, node) in &bones {
        humanoid.set_bone(*bone, Some(*node));
    }
    builder.extend_with(VrmAnimation {
        humanoid,
        expressions: vec![
            AnimatedExpression {
                name: ExpressionName::Preset(ExpressionPreset::Happy),
                node: happy,
            },
            AnimatedExpression {
                name: ExpressionName::Custom("smirk".to_owned()),
                node: smirk,
            },
        ],
        look_at: Some(AnimatedLookAt {
            node: Some(gaze),
            offset_from_head: Some(Vec3::new(0.0, 0.06, 0.0)),
        }),
    });
    Dancer {
        model: builder.finish().expect("a valid dancer"),
        bones,
    }
}

fn export(model: &Model) -> Result<Exported, Error> {
    Export::with_exporter(model, Arc::new(VrmAnimationExporter)).to_bytes("dance.vrma")
}

fn import(bytes: Vec<u8>) -> Model {
    Import::named_bytes(
        "dance.vrma",
        bytes,
        Arc::new(Registry::new().with_importer(VrmAnimationImporter)),
    )
    .run()
    .expect("the written animation is read")
}

fn posed(model: &Model, time: f32) -> (Pose, Vec<Mat4>) {
    let mut pose = Pose::rest(model);
    model.animations[0].apply(time, &mut pose);
    let mut world = vec![Mat4::IDENTITY; model.nodes.len()];
    for node in model.order() {
        let parent = model.parent_world(node, &world);
        world[node.index()] = parent * pose.local(node).to_matrix();
    }
    (pose, world)
}

fn positions(model: &Model, time: f32) -> (Pose, Vec<Vec3>) {
    let (pose, world) = posed(model, time);
    let placed = world
        .iter()
        .map(|matrix| matrix.w_axis.truncate())
        .collect();
    (pose, placed)
}

fn turn(matrix: Mat4) -> Quat {
    Transform::from_matrix(matrix).rotation
}

fn near(actual: Vec3, expected: Vec3) -> bool {
    (actual - expected).abs().max_element() <= NEAR
}

fn sided(bone: HumanBone, sign: f32) -> HumanBone {
    match sign > 0.0 {
        true => bone,
        false => bone.mirrored(),
    }
}

fn written_humanoid(read: &Model) -> &Humanoid {
    &read
        .extensions
        .get::<VrmAnimation>()
        .expect("a VRM animation")
        .humanoid
}

fn assert_same_motion(source: &Model, bones: &[(HumanBone, NodeId)], read: &Model) {
    let humanoid = written_humanoid(read);
    let (_, source_start) = posed(source, 0.0);
    let (_, written_start) = posed(read, 0.0);
    for time in CHECKED {
        let (_, source_world) = posed(source, time);
        let (_, written_world) = posed(read, time);
        for (human, node) in bones
            .iter()
            .filter(|(human, _)| !matches!(human, HumanBone::LeftEye | HumanBone::RightEye))
        {
            let written = humanoid.bone(*human).expect("a written bone");
            let (expected, actual) = (
                source_world[node.index()].w_axis.truncate(),
                written_world[written.index()].w_axis.truncate(),
            );
            assert!(
                near(actual, expected),
                "{human} at {time}: {actual} != {expected}"
            );
            let source_turn =
                turn(source_world[node.index()]) * turn(source_start[node.index()]).inverse();
            let written_turn = turn(written_world[written.index()])
                * turn(written_start[written.index()]).inverse();
            assert!(
                source_turn.angle_between(written_turn) < TURN,
                "{human} turns at {time}: {written_turn} != {source_turn}"
            );
        }
    }
}

#[test]
fn vrma_export_reads_back_as_the_same_motion() {
    let Dancer { model, bones } = dancer();
    let exported = export(&model).expect("the animation is written");
    assert!(
        exported.warnings.iter().any(|warning| matches!(
            warning,
            Warning::Unsupported(text) if text.contains("motion of 2 other nodes")
        )),
        "{:?}",
        exported.warnings
    );

    let json = document(&exported.bytes);
    assert!(
        json["extensionsUsed"]
            .as_array()
            .expect("extensions")
            .contains(&serde_json::json!("VRMC_vrm_animation"))
    );
    let described = &json["extensions"]["VRMC_vrm_animation"];
    assert_eq!(described["specVersion"], "1.0");
    assert!(described["humanoid"]["humanBones"]["leftEye"].is_null());
    assert!(described["humanoid"]["humanBones"]["leftUpperArm"]["node"].is_u64());

    let read = import(exported.bytes);
    let animation = read
        .extensions
        .get::<VrmAnimation>()
        .expect("a VRM animation");
    assert_eq!(animation.humanoid.missing().count(), 0);
    assert_eq!(animation.humanoid.bone(HumanBone::LeftEye), None);
    assert_eq!(
        animation
            .expressions
            .iter()
            .map(|expression| expression.name.clone())
            .collect::<Vec<_>>(),
        [
            ExpressionName::Preset(ExpressionPreset::Happy),
            ExpressionName::Custom("smirk".to_owned()),
        ]
    );
    let look_at = animation.look_at.expect("a look-at");
    assert_eq!(look_at.offset_from_head, Some(Vec3::new(0.0, 0.06, 0.0)));

    let rest = read.world_transforms();
    let bone = |bone: HumanBone| animation.humanoid.bone(bone).expect("a mapped bone");
    for (shoulder, hand, side) in [
        (HumanBone::LeftUpperArm, HumanBone::LeftHand, 1.0),
        (HumanBone::RightUpperArm, HumanBone::RightHand, -1.0),
    ] {
        let reach = rest[bone(hand).index()].w_axis.truncate()
            - rest[bone(shoulder).index()].w_axis.truncate();
        assert!(
            near(reach.normalize(), Vec3::X * side),
            "{shoulder} rests in a T-pose: {reach}"
        );
    }
    for (_, node) in animation.humanoid.bones() {
        assert_eq!(read.node(node).transform.rotation, Quat::IDENTITY);
    }
    let hips = bone(HumanBone::Hips);
    for channel in &read.animations[0].channels {
        if let Track::Translation(_) = channel.track
            && animation
                .humanoid
                .bones()
                .any(|(_, node)| node == channel.target)
        {
            assert_eq!(channel.target, hips, "only the hips move");
        }
    }

    assert_same_motion(&model, &bones, &read);
    for time in CHECKED {
        let (pose, _) = positions(&read, time);
        let happy = animation
            .expression_weights(&pose)
            .find(|(name, _)| name.as_str() == "happy")
            .map(|(_, weight)| weight)
            .expect("a happy weight");
        let source_happy = positions(&model, time).0.local(NodeId(
            model
                .nodes
                .iter()
                .position(|node| node.name == "happy")
                .expect("happy") as u32,
        ));
        assert!(
            (happy - source_happy.translation.x.clamp(0.0, 1.0)).abs() < NEAR,
            "happy at {time}"
        );
    }
    let (pose, _) = positions(&read, 0.5);
    let gaze = animation.gaze(&pose).expect("a gaze");
    assert!(
        (gaze.yaw - GAZE_YAW).abs() < NEAR && gaze.pitch.abs() < NEAR,
        "{gaze:?}"
    );
}

#[test]
fn vrma_export_needs_a_humanoid_and_an_animation() {
    let mut builder = ModelBuilder::new();
    let first = builder.add_node(Node::new("a"));
    let mut second = Node::new("b").transform(Transform::from_translation(Vec3::Y));
    second.parent = Some(first);
    builder.add_node(second);
    builder.add_animation(Animation {
        name: "wave".to_owned(),
        channels: vec![Channel {
            target: first,
            track: Track::Rotation(Curve::linear(
                vec![0.0, 1.0],
                vec![Quat::IDENTITY, Quat::from_rotation_y(1.0)],
            )),
        }],
    });
    let shapeless = builder.finish().expect("a valid model");
    match export(&shapeless) {
        Err(Error::Unmet {
            requirement: Requirement::Humanoid { missing },
            ..
        }) => assert!(missing.contains(&HumanBone::Hips), "{missing:?}"),
        other => panic!("expected a missing humanoid, got {other:?}"),
    }

    let mut still = dancer().model;
    still.animations.clear();
    match export(&still) {
        Err(Error::Unmet {
            requirement: Requirement::Animation,
            ..
        }) => {}
        other => panic!("expected a missing animation, got {other:?}"),
    }
}

#[test]
fn vrma_export_aims_tips_past_what_hangs_from_them() {
    for rolls in [Rolls::Natural, Rolls::Twisted] {
        let plain = written(&a_pose(rolls, Attachments::Without));
        let figure = a_pose(rolls, Attachments::Hung);
        let hung = written(&figure);
        assert_same_motion(&figure.model, &figure.bones, &hung);

        let (plain_humanoid, hung_humanoid) = (written_humanoid(&plain), written_humanoid(&hung));
        let (distal, tip) = (
            figure.node(HumanBone::LeftIndexDistal),
            figure.named("IndexTipL"),
        );
        for time in CHECKED {
            let (_, plain_world) = posed(&plain, time);
            let (_, hung_world) = posed(&hung, time);
            for (bone, node) in hung_humanoid.bones() {
                let other = plain_humanoid.bone(bone).expect("the same bones");
                let (one, another) = (hung_world[node.index()], plain_world[other.index()]);
                assert!(
                    near(one.w_axis.truncate(), another.w_axis.truncate())
                        && turn(one).angle_between(turn(another)) < TURN,
                    "{rolls:?}: {bone} at {time} moves with what hangs from it"
                );
            }

            let (_, source) = posed(&figure.model, time);
            let reach =
                source[tip.index()].w_axis.truncate() - source[distal.index()].w_axis.truncate();
            let written_distal = turn(
                hung_world[hung_humanoid
                    .bone(HumanBone::LeftIndexDistal)
                    .expect("a written distal")
                    .index()],
            );
            assert!(
                (written_distal * Vec3::X).angle_between(reach) < TURN,
                "{rolls:?}: the distal at {time} is turned {written_distal}"
            );
        }
    }
}

fn written(figure: &Figure) -> Model {
    import(
        export(&figure.model)
            .expect("the animation is written")
            .bytes,
    )
}

#[test]
fn vrma_export_rests_in_the_vrm_t_pose() {
    use HumanBone::*;
    let mut rests: Vec<Vec<(HumanBone, Vec3)>> = Vec::new();
    for rolls in [Rolls::Natural, Rolls::Twisted] {
        let read = written(&a_pose(rolls, Attachments::Without));
        let humanoid = written_humanoid(&read);
        let rest: Vec<Vec3> = read
            .world_transforms()
            .iter()
            .map(|matrix| matrix.w_axis.truncate())
            .collect();
        let at = |bone: HumanBone| rest[humanoid.bone(bone).expect("a written bone").index()];
        for sign in [1.0, -1.0] {
            let at = |bone: HumanBone| at(sided(bone, sign));
            let out = Vec3::X * sign;
            let thumb = Vec3::new(sign, 0.0, 1.0).normalize();
            let chains = [
                (LeftUpperArm, LeftLowerArm, out),
                (LeftLowerArm, LeftHand, out),
                (LeftHand, LeftMiddleProximal, out),
                (LeftIndexProximal, LeftIndexIntermediate, out),
                (LeftIndexIntermediate, LeftIndexDistal, out),
                (LeftMiddleProximal, LeftMiddleIntermediate, out),
                (LeftMiddleIntermediate, LeftMiddleDistal, out),
                (LeftRingProximal, LeftRingIntermediate, out),
                (LeftRingIntermediate, LeftRingDistal, out),
                (LeftLittleProximal, LeftLittleIntermediate, out),
                (LeftLittleIntermediate, LeftLittleDistal, out),
                (LeftThumbMetacarpal, LeftThumbProximal, thumb),
                (LeftThumbProximal, LeftThumbDistal, thumb),
                (LeftUpperLeg, LeftLowerLeg, Vec3::NEG_Y),
                (LeftLowerLeg, LeftFoot, Vec3::NEG_Y),
            ];
            for (from, to, direction) in chains {
                let actual = at(to) - at(from);
                assert!(
                    actual.angle_between(direction) < SQUARE,
                    "{rolls:?}: {} points {actual}",
                    sided(from, sign)
                );
            }
            let wrist = at(LeftHand);
            let palm =
                -sign * (at(LeftIndexProximal) - wrist).cross(at(LeftLittleProximal) - wrist);
            assert!(
                palm.angle_between(Vec3::NEG_Y) < SQUARE,
                "{rolls:?}: the palm faces {palm}"
            );
            let stride = at(LeftToes) - at(LeftFoot);
            let level = Vec3::new(stride.x, 0.0, stride.z);
            assert!(
                level.angle_between(Vec3::Z) < SQUARE,
                "{rolls:?}: the toes point {stride}"
            );
        }
        rests.push(
            humanoid
                .bones()
                .map(|(bone, node)| (bone, rest[node.index()]))
                .collect(),
        );
    }
    let [natural, twisted] = &rests[..] else {
        unreachable!("two figures")
    };
    assert_eq!(natural.len(), twisted.len());
    for ((bone, one), (other_bone, other)) in natural.iter().zip(twisted) {
        assert_eq!(bone, other_bone);
        assert!(
            (*one - *other).abs().max_element() < SAME,
            "bone rolls move {bone}: {one} != {other}"
        );
    }
}

#[test]
fn vrma_export_keeps_hand_and_foot_orientations() {
    use HumanBone::*;
    for rolls in [Rolls::Natural, Rolls::Twisted] {
        let figure = a_pose(rolls, Attachments::Without);
        let read = written(&figure);
        assert_same_motion(&figure.model, &figure.bones, &read);

        let humanoid = written_humanoid(&read);
        let rest = figure.model.world_transforms();
        let source_at =
            |world: &[Mat4], bone: HumanBone| world[figure.node(bone).index()].w_axis.truncate();
        for time in CHECKED {
            let (_, source) = posed(&figure.model, time);
            let (_, written) = posed(&read, time);
            let written_turn = |bone: HumanBone| {
                turn(written[humanoid.bone(bone).expect("a written bone").index()])
            };
            for sign in [1.0, -1.0] {
                let on = |bone: HumanBone| sided(bone, sign);
                let at = |bone: HumanBone| source_at(&source, on(bone));

                let wrist = at(LeftHand);
                let reach = (at(LeftMiddleProximal) - wrist).normalize();
                let back =
                    sign * (at(LeftIndexProximal) - wrist).cross(at(LeftLittleProximal) - wrist);
                let back = (back - reach * back.dot(reach)).normalize();
                let hand = written_turn(on(LeftHand));
                assert!(
                    (hand * (Vec3::X * sign)).angle_between(reach) < TURN
                        && (hand * Vec3::NEG_Y).angle_between(-back) < TURN,
                    "{rolls:?}: {} at {time} is turned {hand}",
                    on(LeftHand)
                );

                let (foot, toes) = (figure.node(on(LeftFoot)), figure.node(on(LeftToes)));
                let stride = source_at(&rest, on(LeftToes)) - source_at(&rest, on(LeftFoot));
                let level = Vec3::new(stride.x, 0.0, stride.z).normalize();
                let moved = turn(source[foot.index()]) * turn(rest[foot.index()]).inverse();
                let written_foot = written_turn(on(LeftFoot));
                assert!(
                    (written_foot * Vec3::Z).angle_between(moved * level) < TURN
                        && (written_foot * Vec3::Y).angle_between(moved * Vec3::Y) < TURN,
                    "{rolls:?}: {} at {time} is turned {written_foot}",
                    on(LeftFoot)
                );
                let toes_moved = turn(source[toes.index()]) * turn(rest[toes.index()]).inverse();
                let written_toes = written_turn(on(LeftToes));
                assert!(
                    (written_toes * Vec3::Z).angle_between(toes_moved * level) < TURN
                        && (written_toes * Vec3::Y).angle_between(toes_moved * Vec3::Y) < TURN,
                    "{rolls:?}: {} at {time} is turned {written_toes}",
                    on(LeftToes)
                );
            }
        }
    }
}
