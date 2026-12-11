use std::sync::Arc;

use animator_wardrobe::{Wardrobe, undressed};
use rikka_humanoid::Anatomy;
use rikka_mmd::PmxImporter;
use rikka_model_core::{Import, MaterialId, Model, Registry};
use rikka_physics_tailor::{Budget, ClothAnalysis, ClothAsset, ClothSettings, VertexKey};

const MIKU: &[u8] = include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/miku.pmx");

fn miku() -> Model {
    Import::named_bytes(
        "miku.pmx",
        MIKU.to_vec(),
        Arc::new(Registry::new().with_importer(PmxImporter)),
    )
    .run()
    .expect("the sample reads")
}

fn vertices_of(model: &Model, materials: &[MaterialId]) -> Vec<VertexKey> {
    let mut vertices = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else {
            continue;
        };
        let mesh = model.mesh(mesh);
        for submesh in mesh.submeshes.iter().filter(|submesh| {
            submesh
                .material
                .is_some_and(|material| materials.contains(&material))
        }) {
            let first = submesh.first_index as usize;
            let range = first..first + submesh.index_count as usize;
            vertices.extend(
                mesh.indices[range]
                    .iter()
                    .map(|vertex| VertexKey::new(rikka_model_core::NodeId(index as u32), *vertex)),
            );
        }
    }
    vertices.sort_unstable();
    vertices.dedup();
    vertices
}

#[test]
fn undressed_garments_leave_the_cloth() {
    let model = miku();
    let anatomy = Anatomy::recognize(&model);
    let settings = ClothSettings::new();
    let dressed = ClothAnalysis::new(&model, &anatomy, &settings).expect("the sample analyses");
    let wardrobe = Wardrobe::from_model(&model);
    let simulated: Vec<MaterialId> = wardrobe
        .garments()
        .iter()
        .filter(|garment| {
            let vertices = vertices_of(&model, &garment.materials);
            dressed
                .pieces()
                .iter()
                .any(|piece| vertices.iter().any(|vertex| piece.contains(*vertex)))
        })
        .flat_map(|garment| garment.materials.iter().copied())
        .collect();
    assert!(!simulated.is_empty(), "the sample has simulated garments");
    let stripped = undressed(&model, &simulated);
    let undressed_analysis =
        ClothAnalysis::new(&stripped, &anatomy, &settings).expect("the stripped sample analyses");
    let kept: Vec<MaterialId> = (0..model.materials.len() as u32)
        .map(MaterialId)
        .filter(|material| !simulated.contains(material))
        .collect();
    let kept = vertices_of(&model, &kept);
    let gone: Vec<VertexKey> = vertices_of(&model, &simulated)
        .into_iter()
        .filter(|vertex| kept.binary_search(vertex).is_err())
        .collect();
    assert!(!gone.is_empty());
    assert!(
        undressed_analysis
            .pieces()
            .iter()
            .all(|piece| gone.iter().all(|vertex| !piece.contains(*vertex))),
        "no piece keeps a vertex of an undressed garment"
    );
    ClothAsset::build(&stripped, &anatomy, &settings, Budget::default())
        .expect("the stripped sample tailors");
}
