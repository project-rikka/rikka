use std::sync::Arc;

use rikka_fbx::FbxExporter;
use rikka_model_core::glam::{Mat4, Vec3};
use rikka_model_core::{
    CoordinateSystem, Import, ImportOptions, MemoryResolver, Model, Shading, Track,
};

use crate::support::{TEXTURE, exported, read, registry, written};

const KNIGHT: &[u8] = include_bytes!("../assets/knight.fbx");

fn knight() -> Model {
    Import::named_bytes("knight.fbx", KNIGHT.to_vec(), registry())
        .resolver(Arc::new(
            MemoryResolver::new().with_file("knight_texture.png", TEXTURE.to_vec()),
        ))
        .run()
        .expect("the sample knight is read")
}

#[test]
fn knight_reads_in_metres_with_skin_textures_and_takes() {
    let model = knight();

    assert_eq!(model.metadata.importer, "FBX");
    assert_eq!(model.metadata.coordinates, CoordinateSystem::CANONICAL);
    assert_eq!(model.metadata.unit_scale, 1.0);
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    assert!(model.triangle_count() > 1000, "{}", model.triangle_count());
    model.validate().expect("the model holds together");
    let bounds = model.bounds();
    let height = bounds.max.y - bounds.min.y;
    assert!((0.5..4.0).contains(&height), "{height} metres tall");

    assert_eq!(model.images.len(), 1);
    assert_eq!(model.images[0].bytes.as_ref(), TEXTURE);
    assert!(
        model
            .materials
            .iter()
            .any(|material| material.textures.base_color.is_some())
    );

    assert!(model.skins[0].joint_count() > 10);
    let mesh = model
        .meshes
        .iter()
        .find(|mesh| mesh.vertices.is_skinned())
        .expect("a skinned mesh");
    assert!(
        mesh.vertices
            .weights
            .iter()
            .all(|weight| (weight.element_sum() - 1.0).abs() < 1e-3)
    );

    assert!(model.animations.len() > 10, "{}", model.animations.len());
    for animation in &model.animations {
        assert!(animation.duration() > 0.0, "{}", animation.name);
        for channel in &animation.channels {
            let first = match &channel.track {
                Track::Translation(curve) | Track::Scale(curve) => curve.times.first().copied(),
                Track::Rotation(curve) => curve.times.first().copied(),
                Track::Weights(weights) => weights.times.first().copied(),
            };
            assert_eq!(first, Some(0.0), "{}", animation.name);
        }
    }
}

#[test]
fn skinned_mesh_keeps_bind_pose() {
    let model = knight();
    let world = model.world_transforms();
    let mut checked = 0;

    for (index, node) in model.nodes.iter().enumerate() {
        let (Some(mesh), Some(skin)) = (node.mesh, node.skin) else {
            continue;
        };
        let mesh = model.mesh(mesh);
        let skin = model.skin(skin);
        let palette: Vec<Mat4> = skin
            .joints
            .iter()
            .zip(&skin.inverse_bind)
            .map(|(joint, bind)| world[joint.index()] * *bind)
            .collect();

        for (vertex, position) in mesh.vertices.positions.iter().enumerate().step_by(37) {
            let joints = mesh.vertices.joints[vertex];
            let weights = mesh.vertices.weights[vertex];
            let mut skinned_position = Vec3::ZERO;
            for slot in 0..4 {
                skinned_position += (palette[usize::from(joints[slot])] * position.extend(1.0))
                    .truncate()
                    * weights[slot];
            }
            let rigid_position = world[index].transform_point3(*position);
            assert!(
                (skinned_position - rigid_position).length() < 1e-3,
                "node {index} vertex {vertex}: {skinned_position} against {rigid_position}"
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked} vertices of the knight are bound");
}

#[test]
fn knight_round_trips_through_binary_and_text() {
    let model = knight();
    let bounds = model.bounds();

    for again in [
        written(&model),
        read("written.fbx", exported(&model, FbxExporter::text())),
    ] {
        assert_eq!(again.nodes.len(), model.nodes.len());
        assert_eq!(again.meshes.len(), model.meshes.len());
        assert_eq!(again.skins.len(), model.skins.len());
        assert_eq!(again.animations.len(), model.animations.len());
        assert_eq!(again.triangle_count(), model.triangle_count());
        assert_eq!(again.images.len(), model.images.len());
        let reread = again.bounds();
        assert!((bounds.min - reread.min).length() < 1e-3);
        assert!((bounds.max - reread.max).length() < 1e-3);
        for (before, after) in model.materials.iter().zip(&again.materials) {
            assert!((before.base_color - after.base_color).length() < 1e-3);
            let (Shading::Pbr(one), Shading::Pbr(two)) = (before.shading, after.shading) else {
                panic!("physical surfaces");
            };
            assert!((one.roughness - two.roughness).abs() < 1e-2);
            assert!((one.metallic - two.metallic).abs() < 1e-2);
        }
    }
}

#[test]
fn import_honours_target_coordinates_and_scale() {
    let plain = knight().bounds();
    let turned = Import::named_bytes("knight.fbx", KNIGHT.to_vec(), registry())
        .options(
            ImportOptions::new()
                .coordinates(CoordinateSystem::RIGHT_HANDED_Z_UP)
                .scale(2.0),
        )
        .run()
        .expect("the knight in another system")
        .bounds();

    assert!(((turned.max.z - turned.min.z) - (plain.max.y - plain.min.y) * 2.0).abs() < 1e-2);
}
