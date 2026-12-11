use rikka_model_core::glam::{Vec2, Vec3, Vec4};
use rikka_model_core::{Material, Mesh, Model, ModelBuilder, Node, Submesh, Vertices};

pub(crate) fn grid(columns: u32, rows: u32, spacing: f32, at: impl Fn(f32, f32) -> Vec3) -> Mesh {
    let index = |row: u32, column: u32| row * columns + column;
    let positions: Vec<Vec3> = (0..rows)
        .flat_map(|row| {
            let at = &at;
            (0..columns).map(move |column| at(column as f32 * spacing, row as f32 * spacing))
        })
        .collect();
    let mut indices = Vec::new();
    for row in 0..rows - 1 {
        for column in 0..columns - 1 {
            indices.extend([
                index(row, column),
                index(row, column + 1),
                index(row + 1, column),
            ]);
            indices.extend([
                index(row, column + 1),
                index(row + 1, column + 1),
                index(row + 1, column),
            ]);
        }
    }
    let count = positions.len();
    Mesh {
        vertices: Vertices {
            uvs: positions.iter().map(|at| Vec2::new(at.x, at.y)).collect(),
            positions,
            normals: vec![Vec3::Z; count],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); count],
            ..Vertices::default()
        },
        submeshes: vec![Submesh {
            name: "sheet".into(),
            first_index: 0,
            index_count: indices.len() as u32,
            material: None,
            bounds: Default::default(),
        }],
        indices,
        ..Mesh::new("sheet")
    }
}

pub(crate) fn model_of(mut mesh: Mesh, material: Material) -> Model {
    let mut builder = ModelBuilder::new();
    let material = builder.add_material(material);
    for submesh in &mut mesh.submeshes {
        submesh.material = Some(material);
    }
    let mesh = builder.add_mesh(mesh);
    builder.add_node(Node::new("sheet").mesh(mesh));
    builder.finish().expect("a model")
}

pub(crate) fn standing_sheet() -> Model {
    let mesh = grid(13, 11, 0.05, |x, y| Vec3::new(x - 0.3, y, 0.0));
    model_of(mesh, Material::new("cloth").double_sided(true))
}

pub(crate) fn table(top: f32, half: f32) -> Model {
    let mesh = grid(2, 2, 2.0 * half, |x, z| Vec3::new(x - half, top, half - z));
    model_of(mesh, Material::new("wood"))
}
