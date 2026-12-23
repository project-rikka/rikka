use std::sync::Arc;

use animator_garment::{Drape, Error, Garment, Origin, Shape, extract, extract_named};
use animator_wardrobe::Wardrobe;
use rikka_mmd::PmxImporter;
use rikka_model_core::PartSlot;
use rikka_model_core::glam::{Mat4, Vec2, Vec3, Vec4};
use rikka_model_core::{
    Image, Import, Material, MaterialId, Mesh, Model, ModelBuilder, ModelFile, Node, NodeId,
    Registry, Skin, Submesh, Texture, Transform, Vertices,
};

const MIKU: &[u8] = include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/miku.pmx");
const LIFT: Vec3 = Vec3::new(0.0, 1.0, 0.0);

fn miku() -> Model {
    Import::named_bytes(
        "miku.pmx",
        MIKU.to_vec(),
        Arc::new(Registry::new().with_importer(PmxImporter)),
    )
    .run()
    .expect("the sample reads")
}

fn dressed_figure() -> Model {
    let mut builder = ModelBuilder::new();
    let image = builder.add_image(Image::new("skirt.png", vec![1, 2, 3]));
    let texture = builder.add_texture(Texture::new(image));
    let skin_material = builder.add_material(Material::new("skin"));
    let mut skirt = Material::new("skirt").double_sided(true);
    skirt.textures.base_color = Some(texture);
    let skirt = builder.add_material(skirt);
    let positions = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.1, 0.0, 0.0),
        Vec3::new(0.0, 0.1, 0.0),
        Vec3::new(0.3, 0.0, 0.1),
        Vec3::new(0.4, 0.0, 0.1),
        Vec3::new(0.4, 0.2, 0.1),
    ];
    let count = positions.len();
    let mesh = builder.add_mesh(Mesh {
        vertices: Vertices {
            positions,
            normals: vec![Vec3::Z; count],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); count],
            uvs: (0..count).map(|at| Vec2::splat(at as f32 / 10.0)).collect(),
            joints: vec![[1, 0, 0, 0]; count],
            weights: vec![Vec4::new(1.0, 0.0, 0.0, 0.0); count],
            ..Vertices::default()
        },
        indices: vec![0, 1, 2, 3, 4, 5, 3, 5, 2],
        submeshes: vec![
            Submesh {
                name: "skin".into(),
                first_index: 0,
                index_count: 3,
                material: Some(skin_material),
                bounds: Default::default(),
            },
            Submesh {
                name: "skirt".into(),
                first_index: 3,
                index_count: 6,
                material: Some(skirt),
                bounds: Default::default(),
            },
        ],
        ..Mesh::new("body")
    });
    let root = builder.add_node(Node::new("root"));
    let hips = builder.add_node(Node::new("hips").transform(Transform::from_translation(LIFT)));
    builder.attach(root, hips);
    let skin = builder.add_skin(Skin {
        name: "body".into(),
        joints: vec![root, hips],
        inverse_bind: vec![Mat4::IDENTITY, Mat4::IDENTITY],
        skeleton: None,
    });
    builder.add_node(Node::new("body").mesh(mesh).skin(skin));
    builder.finish().expect("a figure")
}

#[test]
fn taken_garment_keeps_its_materials_uvs_and_rest_shape() {
    let figure = dressed_figure();
    let taken = extract(&figure, &[MaterialId(1)]).expect("a garment");
    let model = &taken.model;
    assert_eq!(model.nodes.len(), 1);
    assert_eq!(model.meshes.len(), 1);
    assert!(model.skins.is_empty() && model.animations.is_empty());
    assert_eq!(model.materials.len(), figure.materials.len());
    assert_eq!(model.materials[1], figure.materials[1]);
    assert_eq!(model.materials[0].name, "skin");
    assert!(model.materials[0].textures.base_color.is_none());
    assert_eq!(model.textures, figure.textures);
    assert_eq!(model.images.len(), figure.images.len());
    let mesh = &model.meshes[0];
    assert_eq!(
        mesh.vertices.len(),
        4,
        "only the skirt's vertices are taken"
    );
    assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(mesh.submeshes.len(), 1);
    assert_eq!(mesh.submeshes[0].material, Some(MaterialId(1)));
    assert!(!mesh.vertices.is_skinned());
    let source = &figure.meshes[0].vertices;
    for (taken_vertex, source_vertex) in [3usize, 4, 5, 2].into_iter().enumerate() {
        assert_eq!(mesh.vertices.uvs[taken_vertex], source.uvs[source_vertex]);
        let rest = source.positions[source_vertex] + LIFT;
        let back = taken
            .frame
            .transform_point3(mesh.vertices.positions[taken_vertex]);
        assert!(back.distance(rest) < 1e-5, "{back} is not {rest}");
    }
    let bounds = mesh.bounds();
    assert!(
        bounds.min.y.abs() < 1e-6,
        "the garment stands on its origin"
    );
    assert!(bounds.center().x.abs() < 1e-5 && bounds.center().z.abs() < 1e-5);
    assert_eq!(taken.bone, Some(NodeId(1)));
}

#[test]
fn settled_garment_dresses_its_rest_model_in_the_shape() {
    let figure = dressed_figure();
    let rest = extract_named(&figure, &["skirt".to_owned()])
        .expect("a garment")
        .model;
    let mut shape = Shape::of(&rest).expect("a shape");
    for position in &mut shape.positions {
        position.y = 0.01;
    }
    let garment = Garment {
        model: ModelFile::new("figure.pmx"),
        materials: vec!["skirt".into()],
        drape: Drape::Drop,
        origin: Origin::TakenOff,
        hang: None,
        shape: Some(Arc::new(shape.clone())),
    };
    let dressed = garment.dressed(&figure).expect("dressed");
    assert_eq!(
        dressed.rest.meshes[0].vertices.positions,
        rest.meshes[0].vertices.positions
    );
    assert_eq!(dressed.shown.meshes[0].vertices.positions, shape.positions);
    assert_eq!(dressed.shown.materials, dressed.rest.materials);
}

#[test]
fn nothing_to_take_is_refused() {
    let figure = dressed_figure();
    assert!(matches!(
        extract(&figure, &[MaterialId(7)]),
        Err(Error::Empty)
    ));
}

#[test]
fn every_garment_part_of_the_sample_comes_off() {
    let figure = miku();
    let wardrobe = Wardrobe::from_model(&figure);
    let outfit = Default::default();
    let parts: Vec<_> = wardrobe
        .parts(&outfit)
        .into_iter()
        .filter(|part| part.slot.is_garment() && part.slot != PartSlot::Accessories)
        .collect();
    assert!(!parts.is_empty(), "the sample wears clothes");
    for part in parts {
        let names: Vec<String> = part.names().map(str::to_owned).collect();
        let taken = extract_named(&figure, &names)
            .unwrap_or_else(|error| panic!("{:?} cannot come off: {error}", part.slot));
        let materials: Vec<MaterialId> = wardrobe
            .materials(names.iter().map(String::as_str))
            .collect();
        let mesh = &taken.model.meshes[0];
        assert!(mesh.submeshes.iter().all(|submesh| {
            submesh
                .material
                .is_some_and(|material| materials.contains(&material))
        }));
        let size = mesh.bounds().size();
        assert!(
            size.max_element() < 2.0 && size.max_element() > 0.01,
            "{:?} has a garment's size: {size}",
            part.slot
        );
    }
}
