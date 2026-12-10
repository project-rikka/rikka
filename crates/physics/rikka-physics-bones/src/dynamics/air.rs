use glam::{IVec3, Vec3};
use rikka_physics_tailor::Airflow;

const WIND_SCALE: f32 = 1.5;
const WIND_DRIFT: f32 = 0.8;
const TIME_PERIOD: f64 = 4096.0;
const SEEDS: [u64; 3] = [
    0x9e37_79b9_7f4a_7c15,
    0xc2b2_ae3d_27d4_eb4f,
    0x1656_67b1_9e37_79f9,
];

pub(super) fn air_at(airflow: &Airflow, clock: f64, at: Vec3) -> Vec3 {
    let gusting = airflow.turbulence * airflow.velocity.length();
    if gusting <= 0.0 {
        return airflow.velocity;
    }
    let drift = clock.rem_euclid(TIME_PERIOD) as f32 * WIND_DRIFT;
    let sample = at * WIND_SCALE + Vec3::splat(drift);
    airflow.velocity + Vec3::from_array(SEEDS.map(|seed| noise(sample, seed))) * gusting
}

fn noise(at: Vec3, seed: u64) -> f32 {
    let cell = at.floor();
    let base = cell.as_ivec3();
    let t = at - cell;
    let eased = t * t * (Vec3::splat(3.0) - 2.0 * t);
    let corner = |dx: i32, dy: i32, dz: i32| lattice(base + IVec3::new(dx, dy, dz), seed);
    let along_x = |dy: i32, dz: i32| {
        let left = corner(0, dy, dz);
        left + (corner(1, dy, dz) - left) * eased.x
    };
    let along_y = |dz: i32| {
        let low = along_x(0, dz);
        low + (along_x(1, dz) - low) * eased.y
    };
    let near = along_y(0);
    near + (along_y(1) - near) * eased.z
}

fn lattice(cell: IVec3, seed: u64) -> f32 {
    let mut h = seed;
    for coordinate in cell.to_array() {
        h ^= (coordinate as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = h.rotate_left(27).wrapping_mul(0x94d0_49bb_1331_11eb);
    }
    h ^= h >> 31;
    (h >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}
