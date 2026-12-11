use glam::{Vec2, Vec3, Vec4};
use rikka_model_core::{Material, Mesh, Model, ModelBuilder, Node, NodeId, Submesh, Vertices};
use rikka_physics_tailor::{
    BindTarget, Budget, ClothAsset, Loose, Obstacles, Quality, Style, VertexKey,
};

const COLUMNS: u32 = 13;
const ROWS: u32 = 13;
const SPACING: f32 = 0.05;
const LONGEST_OBSTACLE_EDGE: f32 = 0.1;
const FLOOR: f32 = 0.2;

fn cloth_model() -> Model {
    let at = |row: u32, column: u32| row * COLUMNS + column;
    let positions: Vec<Vec3> = (0..ROWS)
        .flat_map(|row| {
            (0..COLUMNS).map(move |column| {
                Vec3::new(column as f32 * SPACING, 1.0 - row as f32 * SPACING, 0.0)
            })
        })
        .collect();
    let mut indices = Vec::new();
    for row in 0..ROWS - 1 {
        for column in 0..COLUMNS - 1 {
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
            normals: vec![Vec3::Z; count],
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
    builder.finish().expect("a cloth model")
}

fn floor_quad() -> Obstacles {
    let mut obstacles = Obstacles::default();
    let corners = [
        Vec3::new(-1.0, FLOOR, -1.0),
        Vec3::new(1.0, FLOOR, -1.0),
        Vec3::new(1.0, FLOOR, 1.0),
        Vec3::new(-1.0, FLOOR, 1.0),
    ];
    obstacles.add([corners[0], corners[2], corners[1]]);
    obstacles.add([corners[0], corners[3], corners[2]]);
    obstacles
}

fn budget() -> Budget {
    Budget::from(Quality::Medium)
}

#[test]
fn unpinned_garment_falls_freely_and_follows_its_cloth() {
    let model = cloth_model();
    let asset = ClothAsset::loose(&model, &Loose::new(budget())).expect("a loose asset");
    assert_eq!(asset.pieces.len(), 1);
    let piece = &asset.pieces[0];
    assert!(
        piece.particles.len() > 20,
        "{} particles",
        piece.particles.len()
    );
    assert!(piece.particles.iter().all(|particle| !particle.pinned));
    assert!(piece.tethers.is_empty());
    assert!(
        piece.particles.iter().all(|particle| !piece
            .style
            .reach_at(particle.reach, particle.spread, particle.depth)
            .is_finite()),
        "a loose garment has no reach limit"
    );
    assert_eq!(piece.bindings.len(), (COLUMNS * ROWS) as usize);
    assert!(piece.bindings.iter().all(|binding| binding.blend == 1.0));
    assert!(
        piece
            .bindings
            .iter()
            .all(|binding| matches!(binding.target, BindTarget::Triangles(_)))
    );
    assert!(asset.body.triangles.is_empty() && asset.body.worn.is_empty());
}

#[test]
fn pinned_vertices_become_pinned_particles() {
    let model = cloth_model();
    let top: Vec<VertexKey> = (0..COLUMNS)
        .map(|column| VertexKey::new(NodeId(0), column))
        .collect();
    let asset = ClothAsset::loose(&model, &Loose::new(budget()).pinned(top)).expect("a hung asset");
    let piece = &asset.pieces[0];
    let pinned: Vec<Vec3> = piece
        .particles
        .iter()
        .filter(|particle| particle.pinned)
        .map(|particle| particle.rest)
        .collect();
    assert!(!pinned.is_empty(), "the top row pins the sheet");
    assert!(
        pinned.iter().all(|rest| rest.y > 1.0 - 2.0 * SPACING),
        "only the top is pinned: {pinned:?}"
    );
    assert!(piece.particles.iter().any(|particle| !particle.pinned));
    assert!(
        !piece.tethers.is_empty(),
        "loose particles are tethered to the pins"
    );
}

#[test]
fn obstacles_become_bounded_static_shells() {
    let model = cloth_model();
    let asset = ClothAsset::loose(&model, &Loose::new(budget()).obstacles(floor_quad()))
        .expect("an asset with obstacles");
    let body = &asset.body;
    assert!(body.triangles.is_empty(), "obstacles are no closed skin");
    assert!(body.colliders.is_empty());
    assert!(
        body.worn.len() >= 400,
        "{} obstacle triangles",
        body.worn.len()
    );
    let area: f32 = body
        .worn
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|corner| body.vertices[corner as usize].rest);
            (b - a).cross(c - a).length() * 0.5
        })
        .sum();
    let extent = (COLUMNS - 1) as f32 * SPACING;
    let across = (2.0 * extent).min(1.0) - (-extent).max(-1.0);
    let reachable = across * 2.0 * extent;
    assert!(
        area >= reachable - 1e-3 && area < 4.0,
        "the split covers the floor the cloth can reach ({reachable}) and drops the rest: {area}"
    );
    for triangle in &body.worn {
        let [a, b, c] = triangle.map(|corner| body.vertices[corner as usize].rest);
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        assert!(longest <= LONGEST_OBSTACLE_EDGE + 1e-5, "edge {longest}");
        assert!((a.y - FLOOR).abs() < 1e-6);
    }
    assert!(
        body.vertices.iter().all(|vertex| {
            vertex.joints[0] == NodeId(0) && vertex.weights == [1.0, 0.0, 0.0, 0.0]
        })
    );
    assert!(
        asset.pieces[0]
            .particles
            .iter()
            .all(|particle| (particle.clearance - (particle.rest.y - FLOOR)).abs() < 0.01),
        "clearance measures the distance to the obstacles"
    );
}

#[test]
fn loose_style_is_unrestrained() {
    let style = Style::loose();
    assert_eq!(style.gravity, 1.0);
    assert_eq!(style.support, 0.0);
    assert!(style.backstop.is_none());
    assert_eq!(style.restore.sample(0.5), 0.0);
    assert_eq!(style.pull.sample(0.5), 0.0);
    assert!(style.self_collision);
}
