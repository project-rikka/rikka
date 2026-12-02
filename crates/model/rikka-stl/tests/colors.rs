use rikka_model_core::glam::{Vec3, Vec4};
use rikka_model_core::{Material, Mesh, ModelBuilder, Node, Submesh, Vertices};
use rikka_stl::StlExporter;

use crate::support::{binary, read, written};

type Case<'a> = (&'a [u8], [u16; 2], [[u8; 4]; 2]);

const TRIANGLE: [[f32; 3]; 4] = [[0.0, 0.0, 1.0], [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

fn colors(bytes: Vec<u8>) -> Vec<[u8; 4]> {
    let model = read(bytes, "painted.stl");
    assert!(model.materials.is_empty(), "STL has no materials");
    let mesh = &model.meshes[0];
    let mut seen: Vec<[u8; 4]> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| mesh.vertices.colors[triangle[0] as usize])
        .collect();
    seen.dedup();
    seen
}

#[test]
fn facet_colours_follow_viscam_and_magics() {
    let mut magics = b"COLOR=".to_vec();
    magics.extend_from_slice(&[255, 255, 255, 255]);
    let red = 1 << 15 | 31 << 10;
    let blue = 31 << 10;
    let cases: [Case; 2] = [
        (
            b"plain header",
            [red, 0],
            [[255, 0, 0, 255], [204, 204, 204, 255]],
        ),
        (
            &magics,
            [blue, 1 << 15],
            [[0, 0, 255, 255], [255, 255, 255, 255]],
        ),
    ];
    for (header, attributes, expected) in cases {
        let facets = attributes.map(|attribute| (TRIANGLE, attribute));
        assert_eq!(colors(binary(header, &facets)), expected);
    }
}

#[test]
fn distinct_material_colours_become_facet_colours() {
    let mut builder = ModelBuilder::new();
    let green =
        builder.add_material(Material::new("green").base_color(Vec4::new(0.0, 1.0, 0.0, 1.0)));
    let white = builder.add_material(Material::new("white").base_color(Vec4::ONE));
    let mut mesh = Mesh::new("pair");
    mesh.vertices = Vertices {
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
        ..Vertices::default()
    };
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    for (first, material) in [(0, green), (3, white)] {
        mesh.submeshes.push(Submesh {
            first_index: first,
            index_count: 3,
            material: Some(material),
            ..Submesh::default()
        });
    }
    let mesh = builder.add_mesh(mesh);
    builder.add_node(Node::new("pair").mesh(mesh));
    let model = builder.finish().expect("a valid model");

    let seen = colors(written(&model, StlExporter::binary()));

    assert_eq!(seen, vec![[0, 255, 0, 255], [255, 255, 255, 255]]);
}
