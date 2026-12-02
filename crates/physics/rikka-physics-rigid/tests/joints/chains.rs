use rikka_physics_geometry::Sphere;
use rikka_physics_math::{Transform, Vec3};
use rikka_physics_rigid::{Body, BodyId, RigidWorld, Spherical};

fn anchor(world: &mut RigidWorld, position: Vec3) -> BodyId {
    world.create_body(Body::fixed().position(position)).unwrap()
}

#[test]
fn spherical_chain_stays_connected() {
    let mut world = RigidWorld::builder().build().unwrap();
    let mut previous = anchor(&mut world, Vec3::new(0.0, 10.0, 0.0));
    let mut links = Vec::new();
    for link in 0..12 {
        let body = world
            .create_body(
                Body::dynamic()
                    .position(Vec3::new(0.5 * (link + 1) as f32, 10.0, 0.0))
                    .shape(Sphere::new(0.15)),
            )
            .unwrap();
        let point = Vec3::new(0.5 * link as f32 + 0.25, 10.0, 0.0);
        world
            .create_joint(Spherical::new(previous, body).frame(Transform::from_translation(point)))
            .unwrap();
        links.push((previous, body, point));
        previous = body;
    }
    for _ in 0..240 {
        world.step(1.0 / 60.0);
    }
    for (index, (a, b, point)) in links.into_iter().enumerate() {
        let start_a = if index == 0 {
            Vec3::new(0.0, 10.0, 0.0)
        } else {
            Vec3::new(0.5 * index as f32, 10.0, 0.0)
        };
        let start_b = Vec3::new(0.5 * (index + 1) as f32, 10.0, 0.0);
        let anchor_a = world.pose(a).unwrap().apply(point - start_a);
        let anchor_b = world.pose(b).unwrap().apply(point - start_b);
        assert!(
            (anchor_a - anchor_b).length() < 0.01,
            "joint {index} opened by {}",
            (anchor_a - anchor_b).length()
        );
    }
    let last = world.pose(previous).unwrap().p;
    assert!(last.y < 9.0, "chain did not fall: {last:?}");
}
