use animator_look::world::{
    Choice, LIGHT_ANCHOR, LIGHT_BONE, LIGHT_FOLLOWS, LIGHT_HOLDER, LIGHT_KIND, LIGHT_PITCH,
    LIGHT_POSITION, LIGHT_YAW, LightAim, LightAnchor, LightFollow, LightFrame, LightKind,
    LightLook, LightPlacement,
};
use animator_prop::{Anchor, Holder};
use rikka_renderer_3d::LightKind as Drawn;
use rikka_renderer_3d::glam::{Mat4, Quat, Vec3};
use rikka_shader_graph::SocketValue;

use crate::support::{wired, world_of};

const NEAR: f32 = 1e-4;

fn close(one: Vec3, two: Vec3) -> bool {
    one.distance(two) < NEAR
}

fn same_frame(one: &LightFrame, two: &LightFrame) -> bool {
    close(one.position, two.position)
        && close(one.toward, two.toward)
        && close(one.across, two.across)
}

#[test]
fn a_placed_spot_stands_where_its_sockets_say() {
    let aim = LightAim {
        yaw: 0.6,
        pitch: -0.4,
    };
    let world = world_of(&wired(&[(
        "world.light",
        vec![
            (LIGHT_KIND, (LightKind::Spot.index() as f32).into()),
            (LIGHT_ANCHOR, (LightAnchor::Placed.index() as f32).into()),
            (LIGHT_POSITION, SocketValue::from([1.0, 2.0, 3.0])),
            (LIGHT_YAW, aim.yaw.into()),
            (LIGHT_PITCH, aim.pitch.into()),
        ],
    )]));
    let light = world.lights[0]
        .light(Vec3::ZERO, Vec3::new(0.0, 1.5, 4.0))
        .expect("the spot builds");
    let Drawn::Spot {
        position,
        direction,
        ..
    } = light.kind
    else {
        panic!("a spot light, got {:?}", light.kind);
    };
    assert!(close(position, Vec3::new(1.0, 2.0, 3.0)), "{position}");
    assert!(close(direction.normalize(), aim.direction()), "{direction}");
}

#[test]
fn placing_an_orbiting_light_keeps_where_it_shines() {
    let focus = Vec3::new(0.3, 1.4, -0.2);
    let eye = Vec3::new(2.0, 1.6, 3.5);
    for anchor in [LightAnchor::Camera, LightAnchor::World] {
        for kind in LightKind::ORDER.iter().copied() {
            for (azimuth, elevation) in [(0.0, 0.0), (2.6, 0.5), (-1.2, -0.3), (0.4, 1.2)] {
                let orbiting = LightLook {
                    kind,
                    anchor,
                    azimuth,
                    elevation,
                    ..LightLook::default()
                };
                let before = orbiting.frame(focus, eye);
                let mut placed = orbiting.clone();
                placed.place(orbiting.placement(focus, eye));
                assert_eq!(placed.anchor, LightAnchor::Placed);
                let after = placed.frame(focus, Vec3::new(-4.0, 0.0, -4.0));
                assert!(
                    same_frame(&before, &after),
                    "{kind:?} {anchor:?} at {azimuth}/{elevation}: {before:?} became {after:?}"
                );
            }
        }
    }
}

#[test]
fn a_placed_light_keeps_its_own_turns() {
    let placed = LightLook {
        anchor: LightAnchor::Placed,
        position: Vec3::new(-1.0, 2.0, 0.5),
        yaw: 7.0,
        pitch: -0.3,
        ..LightLook::default()
    };
    let placement = placed.placement(Vec3::ZERO, Vec3::Z);
    assert_eq!(placement.position, placed.position);
    assert_eq!(placement.aim, placed.aim());
}

#[test]
fn aims_point_where_they_were_taken_from() {
    let directions = [
        Vec3::NEG_Z,
        Vec3::X,
        Vec3::new(0.3, -0.8, 0.5),
        Vec3::new(-2.0, 1.0, 4.0),
        Vec3::new(0.0, -1.0, 0.0),
    ];
    for direction in directions {
        let aim = LightAim::toward(direction);
        assert!(
            close(aim.direction(), direction.normalize()),
            "{direction} became {}",
            aim.direction()
        );
        assert!(aim.across().dot(aim.direction()).abs() < NEAR);
    }
    let behind = LightAim {
        yaw: 3.1,
        pitch: 0.0,
    };
    let past = LightAim {
        yaw: 3.3,
        pitch: 0.0,
    };
    let turned = LightAim::toward_near(past.direction(), behind);
    assert!((turned.yaw - 3.3).abs() < NEAR, "{}", turned.yaw);
    let overhead = LightAim::toward_near(Vec3::NEG_Y, behind);
    assert!((overhead.yaw - behind.yaw).abs() < NEAR);
}

#[test]
fn a_new_light_shines_on_the_focus_from_the_camera_side() {
    let focus = Vec3::new(0.0, 1.3, 0.0);
    for eye in [
        Vec3::new(0.0, 1.5, 4.0),
        Vec3::new(-3.0, 2.5, -1.0),
        Vec3::new(0.0, 6.0, 0.0),
    ] {
        let placement = LightPlacement::in_front(eye, focus);
        let toward = (focus - placement.position).normalize();
        assert!(close(placement.aim.direction(), toward), "from {eye}");
        assert!(
            (placement.position - focus).dot(eye - focus) > 0.0,
            "from {eye}"
        );
        assert!(placement.position.y > focus.y, "from {eye}");
    }
}

#[test]
fn light_inputs_follow_kind_and_anchor() {
    let cases: [(LightKind, LightAnchor, &str, bool); 12] = [
        (LightKind::Spot, LightAnchor::Placed, LIGHT_POSITION, true),
        (LightKind::Spot, LightAnchor::Placed, LIGHT_YAW, true),
        (LightKind::Spot, LightAnchor::Placed, "azimuth", false),
        (LightKind::Spot, LightAnchor::Camera, LIGHT_POSITION, false),
        (LightKind::Spot, LightAnchor::Camera, "distance", true),
        (LightKind::Point, LightAnchor::Placed, LIGHT_PITCH, false),
        (LightKind::Point, LightAnchor::Placed, "inner", false),
        (
            LightKind::Directional,
            LightAnchor::World,
            "distance",
            false,
        ),
        (LightKind::Directional, LightAnchor::Placed, LIGHT_YAW, true),
        (LightKind::Rect, LightAnchor::Placed, "width", true),
        (LightKind::Tube, LightAnchor::World, "length", true),
        (LightKind::Sphere, LightAnchor::World, "color", true),
    ];
    for (kind, anchor, port, expected) in cases {
        assert_eq!(
            kind.reads(anchor, port),
            expected,
            "{kind:?} {anchor:?} {port}"
        );
    }
}

fn following(kind: LightKind) -> LightLook {
    LightLook {
        kind,
        anchor: LightAnchor::Placed,
        position: Vec3::new(0.0, 0.0, -0.5),
        yaw: 0.0,
        pitch: 0.0,
        holder: Some(Holder::item("lamp", Some("head".to_owned()))),
        ..LightLook::default()
    }
}

#[test]
fn light_holder_sockets_reach_the_world() {
    let cases = [
        (LightFollow::World, "Miku", "左手首", None),
        (
            LightFollow::Figure,
            "Miku",
            "左手首",
            Some(Holder::Figure(Anchor {
                figure: "Miku".into(),
                bone: "左手首".into(),
            })),
        ),
        (LightFollow::Figure, "Miku", "", None),
        (
            LightFollow::Item,
            "Lamp",
            "",
            Some(Holder::item("Lamp", None)),
        ),
        (
            LightFollow::Item,
            "Lamp",
            "shade",
            Some(Holder::item("Lamp", Some("shade".into()))),
        ),
        (LightFollow::Item, "", "shade", None),
    ];
    for (follows, holder, bone, expected) in cases {
        let world = world_of(&wired(&[(
            "world.light",
            vec![
                (LIGHT_FOLLOWS, (follows.index() as f32).into()),
                (LIGHT_HOLDER, holder.into()),
                (LIGHT_BONE, bone.into()),
            ],
        )]));
        assert_eq!(
            world.lights[0].holder, expected,
            "{follows:?} {holder} {bone}"
        );
        assert_eq!(
            LightFollow::from_holder(world.lights[0].holder.as_ref()),
            match expected {
                Some(_) => follows,
                None => LightFollow::World,
            }
        );
    }
}

#[test]
fn followed_light_moves_and_turns_with_holder() {
    let holder = Mat4::from_scale_rotation_translation(
        Vec3::splat(3.0),
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        Vec3::new(1.0, 2.0, 0.0),
    );
    let spot = following(LightKind::Spot);
    let parent = spot.parent(|held| (held.item_name() == Some("lamp")).then_some(holder));
    let frame = spot.frame_in(parent, Vec3::ZERO, Vec3::Z);
    assert!(
        close(frame.position, Vec3::new(0.5, 2.0, 0.0)),
        "{}",
        frame.position
    );
    assert!(close(frame.toward, Vec3::NEG_X), "{}", frame.toward);
    let orbiting = LightLook {
        anchor: LightAnchor::World,
        ..spot.clone()
    };
    assert_eq!(orbiting.parent(|_| Some(holder)), None);
    assert_eq!(spot.parent(|_| None), None);
    let unheld = LightLook {
        holder: None,
        ..spot.clone()
    };
    assert_eq!(unheld.parent(|_| Some(holder)), None);
    let parent = parent.expect("the holder resolves");
    let world = LightPlacement {
        position: Vec3::new(0.2, 1.0, 3.0),
        aim: LightAim::toward(Vec3::new(1.0, -1.0, 0.0)),
    };
    let back = world.seen_from(parent).placed_in(parent);
    assert!(close(back.position, world.position));
    assert!(close(back.aim.direction(), world.aim.direction()));
}

#[test]
fn placed_profiles_turn_with_aim() {
    let holder = Mat4::from_rotation_y(0.7);
    for (yaw, pitch) in [(0.0, -1.2), (2.0, -0.3), (-0.6, 0.4)] {
        let spot = LightLook {
            yaw,
            pitch,
            ..following(LightKind::Spot)
        };
        let parent = spot.parent(|_| Some(holder));
        let orientation = spot.profile_orientation(parent).expect("a placed spot");
        let toward = spot.frame_in(parent, Vec3::ZERO, Vec3::Z).toward;
        assert!(close(orientation * Vec3::NEG_Y, toward), "{yaw}/{pitch}");
    }
    let point = LightLook {
        yaw: 1.0,
        ..following(LightKind::Point)
    };
    let orientation = point
        .profile_orientation(Some(holder))
        .expect("a placed point light");
    assert!(close(orientation * Vec3::NEG_Y, Vec3::NEG_Y));
    assert!(close(
        orientation * Vec3::X,
        Quat::from_rotation_y(1.7) * Vec3::X
    ));
    let orbiting = LightLook {
        anchor: LightAnchor::Camera,
        ..point
    };
    assert_eq!(orbiting.profile_orientation(None), None);
}
