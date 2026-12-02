use glam::{Mat4, Vec3};
use rikka_gpu::ComputeBuffer;
use rikka_model_core::NodeId;
use rikka_physics_fluid::{Emission, Error, Inputs, Nozzle};
use rikka_renderer_3d::DRAPE_VERTEX_BYTES;

fn drape(positions: &[Vec3], blend: f32) -> ComputeBuffer {
    let bytes: Vec<u8> = positions
        .iter()
        .flat_map(|at| {
            [
                at.x, at.y, at.z, blend, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
            ]
        })
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(
        bytes.len() as u64,
        positions.len() as u64 * DRAPE_VERTEX_BYTES
    );
    let compute = crate::support::compute();
    let buffer = compute.buffer(bytes.len() as u64).expect("a drape");
    let mut batch = compute.batch();
    batch.write(&buffer, 0, &bytes);
    batch.submit().expect("the drape goes up");
    buffer
}

#[test]
fn drape_moves_fluid_contact_surface() {
    let sheet = crate::support::sheet("sheet", 0.04, 6);
    let raised: Vec<Vec3> = sheet.meshes[0]
        .vertices
        .positions
        .iter()
        .map(|at| *at + Vec3::Y * 0.04)
        .collect();
    let mut fluid = crate::support::fluid(crate::support::small());
    fluid
        .set_substances(&[crate::support::honey()])
        .expect("honey");
    let body = fluid.add_body(&sheet).expect("a sheet");
    let pose = crate::support::placed(&sheet, Mat4::IDENTITY);
    let lifted = drape(&raised, 1.0);
    for frame in 0..=30u32 {
        let mut inputs = Inputs::new()
            .body(body, &pose)
            .drape(body, NodeId(0), &lifted);
        if frame == 0 {
            inputs = inputs.emit(
                Emission::new(0, Nozzle::Blob)
                    .at(Vec3::new(0.0, 0.06, 0.0))
                    .volume(4.0e-6),
            );
        }
        fluid
            .advance_to(f64::from(frame) / 60.0, &inputs)
            .expect("a frame");
    }
    let lowest = crate::support::lowest(&fluid.read_particles().expect("particles"));
    assert!(
        lowest > 0.04,
        "honey fell to {lowest} m, under the draped sheet"
    );
}

#[test]
fn rejects_short_or_unposed_drape() {
    let sheet = crate::support::sheet("sheet", 0.04, 6);
    let positions = &sheet.meshes[0].vertices.positions;
    let mut fluid = crate::support::fluid(crate::support::small());
    let body = fluid.add_body(&sheet).expect("a sheet");
    let pose = crate::support::placed(&sheet, Mat4::IDENTITY);
    let short = drape(&positions[1..], 1.0);
    let refused = fluid.advance_to(
        1.0 / 60.0,
        &Inputs::new()
            .body(body, &pose)
            .drape(body, NodeId(0), &short),
    );
    assert!(
        matches!(refused, Err(Error::DrapeTooSmall { .. })),
        "{refused:?}"
    );
    let whole = drape(positions, 1.0);
    let unposed = fluid.advance_to(1.0 / 60.0, &Inputs::new().drape(body, NodeId(0), &whole));
    assert!(
        matches!(unposed, Err(Error::UnposedDrape(_))),
        "{unposed:?}"
    );
}
