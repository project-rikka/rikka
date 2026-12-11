use rikka_physics_geometry::{Cuboid, Sphere};
use rikka_physics_math::{Transform, Vec3};
use rikka_physics_rigid::{Axis, Body, D6, Motion, RigidWorld};

const DT: f32 = 1.0 / 60.0;

const TIME_TO_SLEEP: f32 = 0.5;

#[test]
fn resting_island_sleeps_and_wakes_on_impact() {
    let mut world = RigidWorld::builder().build().unwrap();
    world
        .create_body(
            Body::fixed()
                .position(Vec3::new(0.0, -1.0, 0.0))
                .shape(Cuboid::new(Vec3::new(10.0, 1.0, 10.0))),
        )
        .unwrap();
    let boxes: Vec<_> = (0..3)
        .map(|level| {
            world
                .create_body(
                    Body::dynamic()
                        .position(Vec3::new(0.0, 0.5 + level as f32, 0.0))
                        .shape(Cuboid::new(Vec3::splat(0.5))),
                )
                .unwrap()
        })
        .collect();
    let character = world
        .create_body(
            Body::dynamic()
                .character()
                .position(Vec3::new(4.0, 0.5, 0.0))
                .shape(Cuboid::new(Vec3::splat(0.5))),
        )
        .unwrap();
    let mut asleep_at = None;
    for step in 0..180 {
        world.step(1.0 / 60.0);
        if asleep_at.is_none() && !world.is_awake(boxes[0]).unwrap() {
            asleep_at = Some(step);
            assert!(
                world
                    .body_move_events()
                    .iter()
                    .any(|event| event.fell_asleep)
            );
        }
    }
    let asleep_at = asleep_at.expect("stack never slept");
    assert!(asleep_at >= 25, "slept too early at step {asleep_at}");
    assert!(boxes.iter().all(|&id| !world.is_awake(id).unwrap()));
    assert!(world.is_awake(character).unwrap());

    let ball = world
        .create_body(
            Body::dynamic()
                .position(Vec3::new(0.0, 6.0, 0.0))
                .shape(Sphere::new(0.3)),
        )
        .unwrap();
    let mut woke = false;
    for _ in 0..90 {
        world.step(1.0 / 60.0);
        woke |= world.is_awake(boxes[2]).unwrap();
    }
    assert!(woke, "impact did not wake the stack");
    assert!(
        world.pose(ball).unwrap().p.y > 3.0,
        "ball fell through the stack"
    );

    world
        .apply_linear_impulse(boxes[0], Vec3::X, Vec3::ZERO)
        .unwrap();
    assert!(boxes.iter().all(|&id| world.is_awake(id).unwrap()));
}

#[test]
fn island_sleeps_exactly_the_sleep_time_after_its_last_poke() {
    let mut world = RigidWorld::builder().build().unwrap();
    world
        .create_body(
            Body::fixed()
                .position(Vec3::new(0.0, -1.0, 0.0))
                .shape(Cuboid::new(Vec3::new(10.0, 1.0, 10.0))),
        )
        .unwrap();
    let place = |x: f32| Vec3::new(x, 0.5, 0.0);
    let [poked, linked] = [-0.75, 0.75].map(|x| {
        world
            .create_body(
                Body::dynamic()
                    .position(place(x))
                    .shape(Cuboid::new(Vec3::splat(0.5))),
            )
            .unwrap()
    });
    let mut link = D6::new(poked, linked).local_frames(
        Transform::from_translation(Vec3::new(0.75, 0.0, 0.0)),
        Transform::from_translation(Vec3::new(-0.75, 0.0, 0.0)),
    );
    for axis in Axis::ALL {
        link = link.motion(axis, Motion::Free);
    }
    world.create_joint(link).unwrap();
    let mut settled = false;
    for _ in 0..240 {
        world.step(DT);
        settled |= !world.is_awake(linked).unwrap();
    }
    assert!(settled, "the pair never slept");

    for _ in 0..20 {
        world.wake(poked).unwrap();
        world.step(DT);
    }
    let mut expected = 0;
    let mut timer = 0.0f32;
    while timer < TIME_TO_SLEEP {
        timer += DT;
        expected += 1;
    }
    world.wake(poked).unwrap();
    for step in 1..=expected {
        world.step(DT);
        let awake = [poked, linked].map(|id| world.is_awake(id).unwrap());
        match step == expected {
            true => assert_eq!(awake, [false; 2], "asleep at step {step}"),
            false => assert_eq!(awake, [true; 2], "awake at step {step}"),
        }
    }
}
