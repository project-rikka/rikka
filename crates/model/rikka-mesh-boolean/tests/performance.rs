use std::collections::HashMap;

use glam::{DVec3, Mat4, Vec3};
use rikka_mesh_boolean::{Boolean, Operand, Operation, Solver};
use rikka_mesh_edit::{EditMesh, Primitive};
use rikka_polymesh::Polymesh;

fn volume_and_closed(mesh: &Polymesh) -> (f64, bool) {
    let mut volume = 0.0;
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    for face in 0..mesh.face_count() {
        let verts = mesh.face_verts(face);
        let points: Vec<DVec3> = verts
            .iter()
            .map(|&vert| mesh.positions[vert as usize].as_dvec3())
            .collect();
        for index in 1..points.len() - 1 {
            volume += points[0].dot(points[index].cross(points[index + 1])) / 6.0;
        }
        for index in 0..verts.len() {
            let (a, b) = (verts[index], verts[(index + 1) % verts.len()]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    (volume, uses.values().all(|&count| count == 2))
}

#[test]
fn large_operands_finish() {
    let mut mesh = EditMesh::new();
    let primitive = Primitive::UvSphere {
        segments: 256,
        rings: 200,
        radius: 1.0,
    };
    mesh.add_primitive(&primitive, Mat4::IDENTITY, true)
        .unwrap();
    let sphere = mesh.to_polymesh();
    for solver in [Solver::Exact, Solver::Fast] {
        let result = Boolean::new(Operation::Difference)
            .operand(&sphere)
            .operand(
                Operand::new(&sphere)
                    .transform(Mat4::from_translation(Vec3::new(0.53, 0.31, 0.17))),
            )
            .solver(solver)
            .compute()
            .unwrap();
        let (volume, closed) = volume_and_closed(&result.mesh);
        assert!(closed, "{solver:?} result is not closed");
        assert!(volume > 0.5 && volume < 4.2, "{solver:?} volume {volume}");
    }
}
