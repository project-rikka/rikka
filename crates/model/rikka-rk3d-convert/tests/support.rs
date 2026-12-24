use std::path::PathBuf;
use std::sync::Arc;

use rikka_fbx::{FbxExporter, FbxImporter};
use rikka_gltf::{GltfExporter, GltfImporter};
use rikka_mmd::{PmxExporter, PmxImporter};
use rikka_model_core::glam::{Mat4, Vec3};
use rikka_model_core::{
    Bounds, Export, Import, ImportOptions, MemoryResolver, MemorySink, Model, ModelFile, NodeId,
    Registry,
};
use rikka_rk3d::{Document, Key};
use rikka_rk3d_convert::{Converted, FromFile, Rk3dFiles};
use rikka_unity::UnityPackages;
use rikka_vrm::{VrmExporter, VrmImporter};

pub(crate) const AVATAR: &str = "rikka-vrm/assets/avatar.vrm";
pub(crate) const MIKU: &str = "rikka-mmd/assets/mmd/miku.pmx";
pub(crate) const KNIGHT: &str = "rikka-fbx/assets/knight.fbx";
pub(crate) const FOX: &str = "rikka-gltf/assets/fox.glb";

pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(
        Registry::new()
            .with_importer(GltfImporter)
            .with_importer(VrmImporter)
            .with_importer(FbxImporter)
            .with_importer(PmxImporter)
            .with_container(Rk3dFiles)
            .with_container(UnityPackages)
            .with_exporter(GltfExporter::binary())
            .with_exporter(VrmExporter)
            .with_exporter(FbxExporter::binary())
            .with_exporter(PmxExporter),
    )
}

pub(crate) fn asset(name: &str) -> PathBuf {
    PathBuf::from("..").join(name)
}

pub(crate) fn key(text: &str) -> Key {
    Key::new(text).unwrap()
}

pub(crate) fn converted(name: &str) -> Converted {
    FromFile::new(&ModelFile::new(asset(name)), registry())
        .convert()
        .unwrap()
}

pub(crate) fn document(name: &str) -> Document {
    converted(name).document
}

pub(crate) fn imported(name: &str) -> Model {
    Import::open(asset(name), registry()).run().unwrap()
}

pub(crate) fn round_trip(model: &Model, name: &str) -> Model {
    let sink = Arc::new(MemorySink::new());
    let exported = Export::new(model, registry())
        .sink(sink.clone())
        .to_bytes(name)
        .unwrap();
    let resolver = sink
        .names()
        .into_iter()
        .fold(MemoryResolver::new(), |resolver, name| {
            let bytes = sink.get(&name).unwrap();
            resolver.with_file(&name, bytes)
        });
    Import::named_bytes(name, exported.bytes, registry())
        .resolver(Arc::new(resolver))
        .options(ImportOptions::new().detailed(true))
        .run()
        .unwrap()
}

pub(crate) fn vertices(model: &Model) -> Vec<Vec3> {
    let worlds = model.world_transforms();
    let mut shown = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.map(|mesh| model.mesh(mesh)) else {
            continue;
        };
        let joints: Option<Vec<Mat4>> = node.skin.map(|skin| {
            let skin = model.skin(skin);
            skin.joints
                .iter()
                .zip(&skin.inverse_bind)
                .map(|(joint, inverse)| worlds[joint.index()] * *inverse)
                .collect()
        });
        let own = worlds[NodeId(index as u32).index()];
        for &vertex in &mesh.indices {
            let vertex = vertex as usize;
            let position = mesh.vertices.positions[vertex];
            let influences = mesh.vertices.influences(vertex);
            let matrix = match (&joints, influences) {
                (Some(joints), Some(influences)) => {
                    let total: f32 = influences.iter().map(|(_, weight)| weight).sum();
                    influences
                        .into_iter()
                        .map(|(joint, weight)| joints[joint as usize] * (weight / total))
                        .fold(Mat4::ZERO, |sum, matrix| sum + matrix)
                }
                _ => own,
            };
            shown.push(matrix.transform_point3(position));
        }
    }
    shown
}

pub(crate) fn bounds(points: &[Vec3]) -> Bounds {
    Bounds::from_points(points.iter().copied())
}

pub(crate) fn assert_same_cloud(one: &[Vec3], other: &[Vec3], tolerance: f32, what: &str) {
    assert_eq!(one.len(), other.len(), "{what}: vertex counts");
    let grid = |points: &[Vec3]| {
        let mut cells: std::collections::HashMap<[i32; 3], Vec<Vec3>> =
            std::collections::HashMap::new();
        for &point in points {
            let cell = (point / 0.05).floor().as_ivec3().to_array();
            cells.entry(cell).or_default().push(point);
        }
        cells
    };
    let cells = grid(other);
    for point in one.iter().step_by(7) {
        let cell = (*point / 0.05).floor().as_ivec3();
        let nearest = (-1..=1)
            .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])))
            .filter_map(|[x, y, z]| cells.get(&[cell.x + x, cell.y + y, cell.z + z]))
            .flatten()
            .map(|held| held.distance(*point))
            .fold(f32::INFINITY, f32::min);
        assert!(nearest <= tolerance, "{what}: {point} is {nearest} away");
    }
}
