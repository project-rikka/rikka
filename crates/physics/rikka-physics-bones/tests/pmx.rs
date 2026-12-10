use rikka_mmd::Pmx;
use rikka_model_core::glam::Vec3;
use rikka_physics_bones::RigSource;

use crate::support::{Run, miku, rig_of};

const SETTLE_TICKS: usize = 360;
const LONGEST_HANG: f32 = 0.5;
const STILL: f32 = 0.01;
const FALL_TICKS: usize = 12;

#[test]
fn pmx_bodies_and_joints_make_the_rig() {
    let model = miku();
    let pmx = model.extensions.get::<Pmx>().expect("a PMX figure");
    let rig = rig_of(&model);
    let counts = rig.counts();
    assert_eq!(rig.source(), RigSource::PmxBodies);
    assert_eq!(counts.bodies, pmx.rigid_bodies.len());
    assert!(counts.joints > 0 && counts.bones > 0, "{counts:?}");
}

#[test]
fn a_resting_figure_hangs_and_settles() {
    let mut run = Run::new(miku());
    run.steps(SETTLE_TICKS);
    assert!(run.instance.is_driven());
    assert!(
        run.instance.worlds().iter().all(|world| world.is_finite()),
        "every bone stays finite"
    );
    assert!(
        run.largest_lag() < LONGEST_HANG,
        "lag {}",
        run.largest_lag()
    );
    assert!(
        run.dynamics.motion() < STILL,
        "motion {}",
        run.dynamics.motion()
    );
}

#[test]
fn lighter_gravity_lets_the_hair_fall_slower() {
    let fallen = |gravity: f32| {
        let mut run = Run::new(miku());
        run.gravity *= gravity;
        run.steps(FALL_TICKS);
        run.largest_lag()
    };
    let (none, light, full) = (fallen(0.0), fallen(0.2), fallen(1.0));
    assert!(
        none < light && light < full * 0.5,
        "none {none}, light {light}, full {full}"
    );
}

#[test]
fn moving_the_figure_swings_its_hair_and_it_settles_again() {
    let mut run = Run::new(miku());
    run.steps(SETTLE_TICKS);
    let resting = run.largest_lag();
    for tick in 1..=12 {
        run.move_to(Vec3::new(0.05 * tick as f32, 0.0, 0.0));
        run.step(&[]);
    }
    let swung = run.largest_lag();
    assert!(swung > resting + 0.01, "resting {resting}, swung {swung}");
    run.steps(SETTLE_TICKS);
    assert!(
        run.largest_lag() < swung,
        "settled {} after swinging {swung}",
        run.largest_lag()
    );
}

#[test]
fn the_same_inputs_swing_the_same_way() {
    let runs: Vec<Vec<_>> = (0..2)
        .map(|_| {
            let mut run = Run::new(miku());
            for tick in 0..90 {
                run.move_to(Vec3::new((tick as f32 * 0.1).sin() * 0.3, 0.0, 0.0));
                run.step(&[]);
            }
            run.instance.worlds().to_vec()
        })
        .collect();
    assert_eq!(runs[0], runs[1]);
}

#[test]
fn held_bones_follow_their_animation() {
    let mut run = Run::new(miku());
    let held = run.dynamics.rig().driven_nodes().to_vec();
    for tick in 1..=30 {
        run.move_to(Vec3::new(0.03 * tick as f32, 0.0, 0.0));
        run.step(&held);
    }
    assert!(!run.instance.is_driven());
    assert!(run.largest_lag() < 1.0e-4, "lag {}", run.largest_lag());
}
