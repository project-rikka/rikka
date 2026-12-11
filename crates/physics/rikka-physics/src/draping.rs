use glam::{Vec3, Vec4};
use rikka_gpu::Compute;
use rikka_model_core::NodeId;
use rikka_physics_cloth::Drape;
use rikka_renderer_3d::{DRAPE_VERTEX_BYTES, Frame};

use crate::error::Result;

const VERTEX_FLOATS: usize = DRAPE_VERTEX_BYTES as usize / 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrapedVertex {
    pub position: Vec3,
    pub blend: f32,
    pub normal: Vec3,
    pub tangent: Vec4,
}

pub(crate) fn read(
    compute: &Compute,
    drapes: &[Drape],
) -> Result<Vec<(NodeId, Vec<DrapedVertex>)>> {
    let mut batch = compute.batch();
    let mut downloads = Vec::with_capacity(drapes.len());
    for drape in drapes {
        drape.ready.wait()?;
        let bytes = u64::from(drape.vertices) * DRAPE_VERTEX_BYTES;
        downloads.push((drape.node, batch.download_range(&drape.buffer, 0, bytes)));
    }
    batch.submit()?;
    downloads
        .into_iter()
        .map(|(node, download)| {
            let bytes = download.wait()?;
            let floats: Vec<f32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| f32::from_le_bytes(*word))
                .collect();
            let vertices = floats
                .as_chunks::<VERTEX_FLOATS>()
                .0
                .iter()
                .map(|vertex| DrapedVertex {
                    position: Vec3::from_slice(&vertex[0..3]),
                    blend: vertex[3],
                    normal: Vec3::from_slice(&vertex[4..7]),
                    tangent: Vec4::from_slice(&vertex[8..12]),
                })
                .collect();
            Ok((node, vertices))
        })
        .collect()
}

pub(crate) fn to_frame(
    frame: &mut Frame,
    drapes: &[Drape],
) -> Vec<(NodeId, rikka_renderer_3d::Drape)> {
    drapes
        .iter()
        .map(|drape| (drape.node, frame.drape(&drape.buffer, &drape.ready)))
        .collect()
}
