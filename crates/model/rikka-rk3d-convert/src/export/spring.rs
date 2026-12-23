use glam::Vec3;
use rikka_rk3d::{PhysBone, VrmSpring};

const FULL_STIFFNESS: f32 = 4.0;

pub(crate) fn spring_from_physbone(physbone: &PhysBone) -> VrmSpring {
    let gravity = physbone.gravity.value;
    VrmSpring {
        stiffness: (physbone.pull.value + physbone.stiffness.value).clamp(0.0, 1.0)
            * FULL_STIFFNESS,
        drag: (1.0 - physbone.spring.value).clamp(0.0, 1.0),
        gravity_power: gravity.abs(),
        gravity_direction: match gravity < 0.0 {
            true => Vec3::Y,
            false => Vec3::NEG_Y,
        },
        center: None,
    }
}

pub(crate) fn physbone_from_spring(spring: &VrmSpring) -> PhysBone {
    let down = -spring.gravity_direction.y;
    PhysBone {
        pull: (spring.stiffness / FULL_STIFFNESS).clamp(0.0, 1.0).into(),
        spring: (1.0 - spring.drag).clamp(0.0, 1.0).into(),
        stiffness: 0.0.into(),
        gravity: (spring.gravity_power * down).clamp(-1.0, 1.0).into(),
        ..PhysBone::default()
    }
}
