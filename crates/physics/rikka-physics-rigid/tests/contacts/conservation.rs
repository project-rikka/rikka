use rikka_physics_collision::Material;
use rikka_physics_geometry::Sphere;
use rikka_physics_math::Vec3;
use rikka_physics_rigid::{Body, RigidWorld, ShapeDef};

#[test]
fn elastic_collision_conserves_momentum_and_energy() {
    let mut world = RigidWorld::builder()
        .gravity(Vec3::ZERO)
        .restitution_threshold(0.0)
        .build()
        .unwrap();
    let bouncy = Material::default().restitution(1.0).friction(0.0);
    let a = world
        .create_body(
            Body::dynamic()
                .position(Vec3::new(-2.0, 0.0, 0.0))
                .linear_velocity(Vec3::new(3.0, 0.0, 0.0))
                .shape(ShapeDef::new(Sphere::new(0.5)).material(bouncy)),
        )
        .unwrap();
    let b = world
        .create_body(
            Body::dynamic()
                .position(Vec3::new(2.0, 0.1, 0.0))
                .linear_velocity(Vec3::new(-1.0, 0.0, 0.0))
                .shape(
                    ShapeDef::new(Sphere::new(0.5))
                        .material(bouncy)
                        .density(2000.0),
                ),
        )
        .unwrap();
    let momentum = |world: &RigidWorld| {
        world.linear_velocity(a).unwrap() * world.mass(a).unwrap()
            + world.linear_velocity(b).unwrap() * world.mass(b).unwrap()
    };
    let energy = |world: &RigidWorld| {
        0.5 * world.mass(a).unwrap() * world.linear_velocity(a).unwrap().length_squared()
            + 0.5 * world.mass(b).unwrap() * world.linear_velocity(b).unwrap().length_squared()
    };
    let p0 = momentum(&world);
    let e0 = energy(&world);
    for _ in 0..120 {
        world.step(1.0 / 60.0);
    }
    assert!(
        world.linear_velocity(a).unwrap().x < 0.0,
        "spheres never collided"
    );
    assert!((momentum(&world) - p0).length() < 1e-3 * p0.length().max(1.0));
    assert!(
        (energy(&world) - e0).abs() < 0.02 * e0,
        "energy {} -> {}",
        e0,
        energy(&world)
    );
}
