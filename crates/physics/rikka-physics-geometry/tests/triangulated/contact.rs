use rikka_physics_math::{Quat, Transform, Vec3};

use rikka_physics_geometry::*;

const SPECULATIVE: f32 = 0.02;

fn contacts(
    a: &Shape,
    b: &Shape,
    transform: Transform,
    cache: &mut TriangulatedContact,
) -> Vec<Manifold> {
    let mut scratch = MeshContactScratch::new(Tolerance::default());
    let mut out = Vec::new();
    collide_triangulated(a, b, transform, SPECULATIVE, cache, &mut scratch, &mut out);
    out
}

fn once(a: &Shape, b: &Shape, transform: Transform) -> Vec<Manifold> {
    contacts(a, b, transform, &mut TriangulatedContact::new())
}

fn grid_mesh(identify_edges: bool, materials: bool) -> Shape {
    let cells = 8u32;
    let mut vertices = Vec::new();
    for x in 0..=cells {
        for z in 0..=cells {
            vertices.push(Vec3::new(x as f32 - 4.0, 0.0, z as f32 - 4.0));
        }
    }
    let mut indices = Vec::new();
    let mut material = Vec::new();
    for x in 0..cells {
        for z in 0..cells {
            let i1 = z + (cells + 1) * x;
            let i2 = i1 + 1;
            let i3 = i2 + cells + 1;
            let i4 = i3 - 1;
            indices.extend_from_slice(&[i1, i2, i3, i3, i4, i1]);
            let m = u8::from(materials && x >= 4);
            material.extend_from_slice(&[m, m]);
        }
    }
    let def = MeshDef::new(&vertices, &indices)
        .materials(&material)
        .identify_edges(identify_edges);
    Shape::Mesh(MeshShape::new(
        TriangleMesh::build(&def).expect("grid").mesh,
    ))
}

fn resting(position: Vec3, rotation: Quat) -> Transform {
    Transform::new(position, rotation).inverse()
}

fn horizontal(manifolds: &[Manifold]) -> f32 {
    manifolds
        .iter()
        .map(|manifold| manifold.normal.x.abs().max(manifold.normal.z.abs()))
        .fold(0.0, f32::max)
}

#[test]
fn sliding_box_sees_no_internal_edges() {
    let cube = Shape::Cuboid(Cuboid::new(Vec3::splat(0.5)));
    let smooth = grid_mesh(true, false);
    let raw = grid_mesh(false, false);
    let mut ghosts = 0;
    for step in 0..60 {
        let x = -1.5 + step as f32 * 0.05 + 0.001;
        let transform = resting(Vec3::new(x, 0.49, 0.2), Quat::IDENTITY);
        let manifolds = once(&cube, &smooth, transform);
        assert!(!manifolds.is_empty(), "x {x}");
        assert!(horizontal(&manifolds) < 1e-3, "x {x}: {manifolds:?}");
        for manifold in &manifolds {
            assert!(manifold.normal.y < -0.999);
            assert!(manifold.points().iter().all(|point| point.separation < 0.0));
        }
        if horizontal(&once(&cube, &raw, transform)) > 0.5 {
            ghosts += 1;
        }
    }
    assert!(ghosts > 0);
}

#[test]
fn manifolds_split_by_material() {
    let cube = Shape::Cuboid(Cuboid::new(Vec3::new(1.0, 0.5, 1.0)));
    let mesh = grid_mesh(true, true);
    let manifolds = once(
        &cube,
        &mesh,
        resting(Vec3::new(0.0, 0.49, 0.5), Quat::IDENTITY),
    );
    let mut materials: Vec<u32> = manifolds.iter().map(|manifold| manifold.material).collect();
    materials.sort_unstable();
    assert_eq!(materials, vec![0, 1]);
    assert!(manifolds.iter().all(|manifold| manifold.count >= 2));
}
