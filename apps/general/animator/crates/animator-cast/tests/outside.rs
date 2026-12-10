use std::sync::Arc;

use animator_cast::{MmdAxis, MmdPlace, Poser, Shot, Skeleton, settle};
use animator_motion::{OutsideParent, OutsideParentKey, ParentSubject, Take};
use animator_prop::Anchor;
use rikka_model::glam::{Mat4, Quat, Vec3};
use rikka_model::humanoid::Anatomy;
use rikka_model::{Import, Instance, Model, registry};

const MIKU: &[u8] = include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/miku.pmx");
const NEAR: f32 = 1e-4;

struct Figure {
    skeleton: Skeleton,
    instance: Instance,
}

impl Figure {
    fn new() -> Self {
        let model: Model = Import::named_bytes("miku.pmx", MIKU.to_vec(), registry())
            .run()
            .expect("the sample figure reads");
        let anatomy = Anatomy::recognize(&model);
        Self {
            skeleton: Skeleton::new(&model, &anatomy, None),
            instance: Instance::new(Arc::new(model)),
        }
    }

    fn world(&self, bone: &str) -> Mat4 {
        self.skeleton
            .world_of(&self.instance, bone)
            .expect("a sample bone")
    }

    fn turn(&mut self, bone: &str, turn: Quat, shift: Vec3) {
        let node = self.skeleton.named(bone).expect("a sample bone").node;
        let local = self.instance.pose_mut().local_mut(node).expect("a node");
        local.rotation = turn * local.rotation;
        local.translation += shift;
    }
}

fn parented(keys: &[(ParentSubject, OutsideParent)]) -> Take {
    Take {
        outside_parents: keys
            .iter()
            .map(|(subject, parent)| OutsideParentKey {
                subject: subject.clone(),
                frame: 0,
                parent: parent.clone(),
            })
            .collect(),
        ..Take::default()
    }
}

fn bone(figure: &str, bone: &str) -> OutsideParent {
    OutsideParent::Bone(Anchor {
        figure: figure.into(),
        bone: bone.into(),
    })
}

fn settle_pair(carried: &mut Figure, take: &Take, carrier: &mut Figure) {
    let mut posers = [
        Poser {
            name: "carried",
            skeleton: &carried.skeleton,
            take: Some(take),
            instance: &mut carried.instance,
            moved: true,
        },
        Poser {
            name: "carrier",
            skeleton: &carrier.skeleton,
            take: None,
            instance: &mut carrier.instance,
            moved: true,
        },
    ];
    settle(&mut posers, 0.0);
}

fn assert_near(one: Mat4, two: Mat4) {
    assert!(one.abs_diff_eq(two, NEAR), "{one} != {two}");
}

#[test]
fn mmd_bone_kinds_decide_who_takes_an_outside_parent() {
    let figure = Figure::new();
    let skeleton = &figure.skeleton;
    let named = |name: &str| skeleton.named(name).expect("a sample bone");
    assert!(named("センター").outside_parented);
    assert!(named("左足ＩＫ").outside_parented);
    assert!(!named("頭").outside_parented);
    assert!(named("頭").parents_others);
    assert!(
        skeleton
            .outside_parented()
            .all(|bone| bone.moves || bone.reaches)
    );
}

#[test]
fn root_rides_the_carrier_bone_keeping_its_rest_layout() {
    let mut carried = Figure::new();
    let mut carrier = Figure::new();
    carrier.turn(
        "センター",
        Quat::from_rotation_y(0.7),
        Vec3::new(0.3, 0.1, -0.2),
    );
    let take = parented(&[(ParentSubject::Root, bone("carrier", "右手首"))]);
    settle_pair(&mut carried, &take, &mut carrier);

    let frame = carrier
        .skeleton
        .frame_of(&carrier.instance, "右手首")
        .expect("the wrist frame");
    let node = carried.skeleton.named("センター").expect("center").node;
    assert_near(
        carried.world("センター"),
        frame * carried.skeleton.rest_world(node),
    );
}

#[test]
fn a_bone_sits_on_its_outside_parent_and_ground_cuts_its_own_parent() {
    let mut carried = Figure::new();
    let mut carrier = Figure::new();
    carrier.turn(
        "センター",
        Quat::from_rotation_z(0.4),
        Vec3::new(-0.5, 0.2, 0.0),
    );
    let take = parented(&[(
        ParentSubject::Bone("センター".into()),
        bone("carrier", "頭"),
    )]);
    settle_pair(&mut carried, &take, &mut carrier);
    let head = carrier
        .skeleton
        .frame_of(&carrier.instance, "頭")
        .expect("the head frame");
    assert_near(carried.world("センター"), head);

    let mut grounded = Figure::new();
    let center = grounded.skeleton.named("センター").expect("center").clone();
    let parent = grounded
        .skeleton
        .bone(center.parent.expect("the center has a parent"))
        .expect("a parent bone")
        .name
        .clone();
    grounded.turn(
        &parent,
        Quat::from_rotation_x(0.9),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let take = parented(&[(
        ParentSubject::Bone("センター".into()),
        OutsideParent::Ground,
    )]);
    settle_pair(&mut grounded, &take, &mut carrier);
    assert_near(
        grounded.world("センター"),
        grounded.skeleton.rest_world(center.node),
    );
}

#[test]
fn a_figure_can_carry_its_own_bone() {
    let mut figure = Figure::new();
    let mut carrier = Figure::new();
    figure.turn(
        "センター",
        Quat::from_rotation_y(-0.3),
        Vec3::new(0.0, 0.4, 0.0),
    );
    let take = parented(&[(
        ParentSubject::Bone("左足ＩＫ".into()),
        bone("carried", "右手首"),
    )]);
    settle_pair(&mut figure, &take, &mut carrier);
    let wrist = figure
        .skeleton
        .frame_of(&figure.instance, "右手首")
        .expect("the wrist frame");
    assert_near(figure.world("左足ＩＫ"), wrist);
}

#[test]
fn a_mounted_shot_rides_its_bone_with_a_camera_space_offset() {
    let mount =
        Mat4::from_rotation_translation(Quat::from_rotation_y(1.2), Vec3::new(1.0, 2.0, 3.0));
    let shot = Shot::default().mounted();
    assert!(
        shot.eye(Some(mount))
            .abs_diff_eq(Vec3::new(1.0, 2.0, 3.0), NEAR)
    );
    assert!(shot.placement(Some(mount)).abs_diff_eq(mount, NEAR));

    let mut backed = Shot::default().mounted();
    backed.slide_along(MmdAxis::Z, -10.0, true);
    let offset = backed.eye(Some(mount)) - Vec3::new(1.0, 2.0, 3.0);
    let expected = Quat::from_rotation_y(1.2) * MmdAxis::Z.slide(-10.0);
    assert!(offset.abs_diff_eq(expected, NEAR), "{offset} != {expected}");

    let mut nearer = backed;
    nearer.dolly(1.0, true);
    let closer = nearer.eye(Some(mount)) - Vec3::new(1.0, 2.0, 3.0);
    assert!(closer.length() < offset.length());
}

#[test]
fn places_typed_in_mmd_units_come_back_unchanged() {
    let places = [
        MmdPlace {
            position: Vec3::new(1.5, -2.0, 3.25),
            angles: Vec3::new(30.0, -45.0, 10.0),
        },
        MmdPlace {
            position: Vec3::ZERO,
            angles: Vec3::new(-80.0, 120.0, -170.0),
        },
    ];
    for place in places {
        let (translation, rotation) = place.local();
        let read = MmdPlace::of(translation, rotation);
        assert!(
            read.position.abs_diff_eq(place.position, 1e-4),
            "{place:?}: {read:?}"
        );
        let (_, again) = read.local();
        assert!(
            again.abs_diff_eq(rotation, 1e-4) || again.abs_diff_eq(-rotation, 1e-4),
            "{place:?}: {read:?}"
        );
    }
    let (_, turned) = MmdPlace {
        position: Vec3::ZERO,
        angles: Vec3::new(0.0, -30.0, 0.0),
    }
    .local();
    assert!(turned.abs_diff_eq(MmdAxis::Y.turn(30f32.to_radians()), 1e-5));
}

#[test]
fn relative_places_read_in_the_outside_parent_dialog_units() {
    let cases = [
        (MmdAxis::X, Vec3::new(30.0, 0.0, 0.0)),
        (MmdAxis::Y, Vec3::new(0.0, -30.0, 0.0)),
        (MmdAxis::Z, Vec3::new(0.0, 0.0, -30.0)),
    ];
    for (axis, angles) in cases {
        let place = MmdPlace::of(MmdAxis::Z.slide(2.5), axis.turn(30f32.to_radians()));
        assert!(
            place.position.abs_diff_eq(Vec3::new(0.0, 0.0, 2.5), NEAR),
            "{axis:?}: {}",
            place.position
        );
        assert!(
            place.angles.abs_diff_eq(angles, 1e-3),
            "{axis:?}: {} != {angles}",
            place.angles
        );
    }
}
