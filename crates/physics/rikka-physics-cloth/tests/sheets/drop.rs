use std::sync::Arc;

use glam::{Vec2, Vec3, Vec4};
use rikka_model_core::{Instance, Material, Mesh, Model, ModelBuilder, Node, Submesh, Vertices};
use rikka_physics_cloth::Cloth;
use rikka_physics_tailor::{Budget, ClothAsset, Loose, Obstacles, Quality};

const SIDE: u32 = 21;
const SPACING: f32 = 0.03;
const DROP: f32 = 0.08;
const BOX_HALF: f32 = 0.15;
const BOX_TOP: f32 = 0.5;
const SETTLING: u32 = 600;
const WATCHED: u32 = 240;
const STILL: f32 = 0.005;
const RESTING: f32 = 0.025;
const SUNK: f32 = 0.004;
const DRAPED: f32 = 0.05;

fn lying_sheet() -> Model {
    let half = (SIDE - 1) as f32 * SPACING * 0.5;
    let at = |row: u32, column: u32| row * SIDE + column;
    let positions: Vec<Vec3> = (0..SIDE)
        .flat_map(|row| {
            (0..SIDE).map(move |column| {
                Vec3::new(
                    column as f32 * SPACING - half,
                    BOX_TOP + DROP,
                    row as f32 * SPACING - half,
                )
            })
        })
        .collect();
    let mut indices = Vec::new();
    for row in 0..SIDE - 1 {
        for column in 0..SIDE - 1 {
            indices.extend([at(row, column), at(row + 1, column), at(row, column + 1)]);
            indices.extend([
                at(row, column + 1),
                at(row + 1, column),
                at(row + 1, column + 1),
            ]);
        }
    }
    let count = positions.len();
    let mut builder = ModelBuilder::new();
    let material = builder.add_material(Material::new("cloth"));
    let mesh = builder.add_mesh(Mesh {
        vertices: Vertices {
            positions,
            normals: vec![Vec3::Y; count],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); count],
            uvs: vec![Vec2::ZERO; count],
            ..Vertices::default()
        },
        submeshes: vec![Submesh {
            name: "cloth".into(),
            first_index: 0,
            index_count: indices.len() as u32,
            material: Some(material),
            bounds: Default::default(),
        }],
        indices,
        ..Mesh::new("cloth")
    });
    builder.add_node(Node::new("cloth").mesh(mesh));
    builder.finish().expect("a sheet model")
}

fn table() -> Obstacles {
    table_of(BOX_HALF)
}

fn table_of(half: f32) -> Obstacles {
    let corner = |at: u32| {
        Vec3::new(
            if at & 1 == 0 { -half } else { half },
            if at & 2 == 0 { 0.0 } else { BOX_TOP },
            if at & 4 == 0 { -half } else { half },
        )
    };
    let faces: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut obstacles = Obstacles::default();
    for [a, b, c, d] in faces.map(|face| face.map(corner)) {
        obstacles.add([a, b, c]);
        obstacles.add([a, c, d]);
    }
    obstacles
}

fn inside_table(point: Vec3) -> f32 {
    let horizontal = BOX_HALF - point.x.abs().max(point.z.abs());
    horizontal.min(BOX_TOP - point.y).min(point.y)
}

#[test]
fn dropped_sheet_settles_over_a_static_obstacle() {
    let model = Arc::new(lying_sheet());
    let asset = Arc::new(
        ClothAsset::loose(
            &model,
            &Loose::new(Budget::from(Quality::Medium)).obstacles(table()),
        )
        .expect("a loose sheet"),
    );
    let mut cloth = crate::support::cloth(Cloth::builder().floor(0.0));
    let figure = cloth.add_figure(Arc::clone(&asset)).expect("a figure");
    let instance = Instance::new(Arc::clone(&model));
    for frame in 0..SETTLING {
        crate::support::step(&mut cloth, figure, &instance, frame);
    }
    let settled = crate::support::positions(&mut cloth, figure);
    for frame in SETTLING..SETTLING + WATCHED {
        crate::support::step(&mut cloth, figure, &instance, frame);
    }
    let positions = crate::support::positions(&mut cloth, figure);
    let creep = settled
        .iter()
        .zip(&positions)
        .map(|(then, now)| then.distance(*now))
        .fold(0.0, f32::max);
    let deepest = positions
        .iter()
        .map(|at| inside_table(*at))
        .fold(f32::MIN, f32::max);
    let centre = positions
        .iter()
        .filter(|at| at.x.abs() < BOX_HALF * 0.5 && at.z.abs() < BOX_HALF * 0.5)
        .map(|at| at.y)
        .fold(f32::MIN, f32::max);
    let lowest = positions.iter().map(|at| at.y).fold(f32::MAX, f32::min);
    println!(
        "centre at {centre:.4} m over a top at {BOX_TOP} m, lowest particle {lowest:.4} m, \
         deepest inside the table {:.2} mm, moved {:.2} mm over the last {WATCHED} steps",
        deepest * 1000.0,
        creep * 1000.0
    );
    assert!(
        (BOX_TOP..BOX_TOP + RESTING).contains(&centre),
        "the sheet's middle rests on the table top, not at {centre}"
    );
    assert!(
        deepest < SUNK,
        "the sheet went {:.1} mm into the table",
        deepest * 1000.0
    );
    assert!(
        lowest < BOX_TOP - DRAPED,
        "the sheet's sides hang over the table edges, lowest at {lowest}"
    );
    assert!(
        creep < STILL,
        "the settled sheet still moved {:.1} mm",
        creep * 1000.0
    );
}
