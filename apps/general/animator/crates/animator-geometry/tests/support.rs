use rikka_model_core::glam::{Quat, Vec2, Vec3, Vec4};
use rikka_model_core::{
    Material, Mesh, Model, ModelBuilder, Node, Skin, Submesh, Transform, Vertices,
};

pub(crate) fn quads(materials: &[&str], depths: &[f32]) -> Model {
    let mut builder = ModelBuilder::new();
    let ids: Vec<_> = materials
        .iter()
        .map(|name| builder.add_material(Material::new(*name)))
        .collect();
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let mut submeshes = Vec::new();
    for (at, (depth, material)) in depths.iter().zip(&ids).enumerate() {
        let first = positions.len() as u32;
        positions.extend([
            Vec3::new(-0.5, 0.0, *depth),
            Vec3::new(0.5, 0.0, *depth),
            Vec3::new(0.5, 1.0, *depth),
            Vec3::new(-0.5, 1.0, *depth),
        ]);
        submeshes.push(Submesh {
            name: materials[at].to_owned(),
            first_index: indices.len() as u32,
            index_count: 6,
            material: Some(*material),
            bounds: Default::default(),
        });
        indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    let count = positions.len();
    let mesh = builder.add_mesh(Mesh {
        vertices: Vertices {
            positions,
            normals: vec![Vec3::Z; count],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); count],
            uvs: vec![Vec2::ZERO; count],
            ..Vertices::default()
        },
        submeshes,
        indices,
        ..Mesh::new("quads")
    });
    builder.add_node(Node::new("quads").mesh(mesh));
    builder.finish().expect("a model")
}

pub(crate) fn bent_strip() -> Model {
    let mut builder = ModelBuilder::new();
    let material = builder.add_material(Material::new("strip"));
    let root = builder.add_node(Node::new("root"));
    let mut tip = Node::new("tip").transform(Transform {
        translation: Vec3::new(0.0, 1.0, 0.0),
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    });
    tip.parent = Some(root);
    let tip = builder.add_node(tip);
    let skin = builder.add_skin(Skin {
        name: "strip".into(),
        joints: vec![root, tip],
        inverse_bind: vec![
            rikka_model_core::glam::Mat4::IDENTITY,
            rikka_model_core::glam::Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)),
        ],
        skeleton: None,
    });
    let positions = vec![
        Vec3::new(-0.1, 0.0, 0.0),
        Vec3::new(0.1, 0.0, 0.0),
        Vec3::new(0.1, 2.0, 0.0),
        Vec3::new(-0.1, 2.0, 0.0),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    let mesh = builder.add_mesh(Mesh {
        vertices: Vertices {
            normals: vec![Vec3::Z; 4],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); 4],
            uvs: vec![Vec2::ZERO; 4],
            joints: vec![[0, 0, 0, 0], [0, 0, 0, 0], [1, 0, 0, 0], [1, 0, 0, 0]],
            weights: vec![Vec4::X; 4],
            positions,
            ..Vertices::default()
        },
        submeshes: vec![Submesh {
            name: "strip".into(),
            first_index: 0,
            index_count: 6,
            material: Some(material),
            bounds: Default::default(),
        }],
        indices,
        ..Mesh::new("strip")
    });
    builder.add_node(Node::new("skinned").mesh(mesh).skin(skin));
    builder.finish().expect("a skinned model")
}
