use glam::Vec3;
use rikka_physics_fluid::{Emission, Inputs, Nozzle};

#[test]
fn emitted_volume_matches_rate() {
    let mut fluid = crate::support::fluid(crate::support::small());
    let rate = 4.0e-5;
    let seconds = 30u32;
    for frame in 0..=seconds {
        let inputs = Inputs::new()
            .emit(
                Emission::new(3, Nozzle::Stream { radius: 0.006 })
                    .at(Vec3::new(0.0, 0.5, 0.0))
                    .velocity(Vec3::new(0.0, -0.5, 0.0))
                    .rate(rate),
            )
            .emit(
                Emission::new(
                    4,
                    Nozzle::Shower {
                        radius: 0.01,
                        spread: 0.3,
                    },
                )
                .at(Vec3::new(0.2, 0.5, 0.0))
                .velocity(Vec3::new(0.0, -1.0, 0.0))
                .rate(rate),
            );
        fluid
            .advance_to(f64::from(frame) / 60.0, &inputs)
            .expect("a frame");
    }
    let particles = fluid.read_particles().expect("particles");
    let expected = 2.0 * f64::from(rate) * f64::from(seconds) / 60.0;
    let emitted = particles.len() as f64 * f64::from(fluid.particle_volume());
    let error = (emitted - expected).abs() / expected;
    assert!(error < 0.05, "emitted {emitted} m³ against {expected} m³");
}
