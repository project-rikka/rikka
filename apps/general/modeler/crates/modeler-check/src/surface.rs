use glam::Vec3;
use rikka_mesh_build::rims;
use rikka_mesh_check::Faults;
use rikka_polymesh::Polymesh;
use rikka_rk3d::{Part, PartRef};
use rikka_uv_unwrap::Quality;

use crate::finding::{Finding, Kind};

const MOST_BONES: usize = 4;
const MOST_STRETCH: f32 = 2.5;

fn face_middle(mesh: &Polymesh, face: u32) -> Vec3 {
    let points = mesh.face_verts(face as usize);
    points
        .iter()
        .map(|&point| mesh.positions[point as usize])
        .sum::<Vec3>()
        / points.len().max(1) as f32
}

fn edge_middle(mesh: &Polymesh, edge: u32) -> Vec3 {
    let [a, b] = mesh.edges[edge as usize].map(|point| mesh.positions[point as usize]);
    (a + b) * 0.5
}

fn sample(ids: impl IntoIterator<Item = u32>) -> String {
    let ids: Vec<u32> = ids.into_iter().collect();
    let shown: Vec<String> = ids.iter().take(12).map(ToString::to_string).collect();
    match ids.len() > shown.len() {
        true => format!("{}, …", shown.join(", ")),
        false => shown.join(", "),
    }
}

/// What is wrong with one part on its own.
pub(crate) fn faults(place: &PartRef, part: &Part, has_bones: bool) -> Vec<Finding> {
    let name = place.to_string();
    let mut findings = Vec::new();
    let mut found = |kind: Kind, count: usize, at: Option<Vec3>, what: String| {
        if count > 0 {
            findings.push(Finding {
                at,
                amount: count as f32,
                ..Finding::new(kind, &name, what)
            });
        }
    };
    let mesh = part.mesh.to_polymesh();
    if mesh.face_count() == 0 {
        found(Kind::Loose, 1, None, "it has no faces".to_owned());
        return findings;
    }
    let ids = |faces: &[u32]| sample(faces.iter().map(|&face| part.mesh.faces[face as usize]));
    let faults = Faults::of(&mesh).with_crossings(&mesh);
    let edges = [
        (
            Kind::BrokenMesh,
            &faults.crowded_edges,
            "edges shared by more than two faces",
        ),
        (
            Kind::BrokenMesh,
            &faults.twisted_edges,
            "edges between faces that look opposite ways",
        ),
        (Kind::Loose, &faults.loose_edges, "edges belong to no face"),
    ];
    for (kind, edges, what) in edges {
        let at = edges.first().map(|&edge| edge_middle(&mesh, edge));
        found(kind, edges.len(), at, format!("{} {what}", edges.len()));
    }
    let faces = [
        (
            Kind::InsideOut,
            &faults.inverted_faces,
            "faces of closed pieces look inwards",
        ),
        (
            Kind::BrokenMesh,
            &faults.doubled_faces,
            "faces lie over another face",
        ),
        (Kind::Loose, &faults.flat_faces, "faces have no area"),
    ];
    for (kind, faces, what) in faces {
        let at = faces.first().map(|&face| face_middle(&mesh, face));
        let what = format!("{} {what}; faces {}", faces.len(), ids(faces));
        found(kind, faces.len(), at, what);
    }
    let points = [
        (&faults.pinched_points, "points join separate fans of faces"),
        (&faults.loose_points, "points belong to no face"),
    ];
    for (points, what) in points {
        let at = points.first().map(|&point| mesh.positions[point as usize]);
        found(
            Kind::Loose,
            points.len(),
            at,
            format!("{} {what}", points.len()),
        );
    }
    let pieces = mesh.face_components().ids;
    let expected = expected_crossings(part);
    let crossings: Vec<[u32; 2]> = faults
        .crossings
        .iter()
        .copied()
        .filter(|[a, b]| pieces[*a as usize] == pieces[*b as usize])
        .filter(|[a, b]| {
            let (a, b) = (*a as usize, *b as usize);
            !expected
                .iter()
                .any(|[one, other]| (one[a] && other[b]) || (one[b] && other[a]))
        })
        .collect();
    let at = crossings.first().map(|[face, _]| face_middle(&mesh, *face));
    let crossed: Vec<u32> = crossings.iter().flatten().copied().collect();
    found(
        Kind::SelfCrossing,
        crossings.len(),
        at,
        format!(
            "{} pairs of faces cut through each other; faces {}",
            crossings.len(),
            ids(&crossed)
        ),
    );
    holes(part, &mesh, &mut found);
    weights(part, has_bones, &mesh, &mut found);
    let triangles = part.mesh.triangle_count();
    if let Some(most) = part.definition.expect.max_triangles
        && triangles > most as usize
    {
        let what = format!("{triangles} triangles where {most} are allowed");
        found(
            Kind::TooManyTriangles,
            triangles - most as usize,
            None,
            what,
        );
    }
    layout(part, &mesh, &mut found);
    findings
}

/// The pairs of regions that may cut through each other, as face masks.
fn expected_crossings(part: &Part) -> Vec<[Vec<bool>; 2]> {
    let mask = |region: &rikka_rk3d::ElementRef| {
        let mut mask = vec![false; part.mesh.face_count()];
        let faces = part.mesh.regions.get(&region.key);
        for &id in faces.iter().flat_map(|region| region.faces.iter()) {
            if let Some(face) = part.mesh.face_index(id) {
                mask[face] = true;
            }
        }
        mask
    };
    let pairs = &part.definition.expect.self_intersection;
    pairs
        .iter()
        .map(|pair| [mask(&pair[0]), mask(&pair[1])])
        .collect()
}

type Report<'a> = dyn FnMut(Kind, usize, Option<Vec3>, String) + 'a;

fn holes(part: &Part, mesh: &Polymesh, found: &mut Report<'_>) {
    let expect = &part.definition.expect;
    if expect.closed != Some(true) && expect.openings.is_empty() {
        return;
    }
    let mut open = vec![false; mesh.point_count()];
    for opening in &expect.openings {
        let Some(region) = part.mesh.regions.get(&opening.key) else {
            continue;
        };
        for face in region
            .faces
            .iter()
            .filter_map(|&id| part.mesh.face_index(id))
        {
            for &point in mesh.face_verts(face) {
                open[point as usize] = true;
            }
        }
    }
    let holes: Vec<_> = rims(mesh)
        .into_iter()
        .filter(|rim| !rim.points.iter().all(|&point| open[point as usize]))
        .collect();
    let at = holes
        .first()
        .map(|rim| mesh.positions[rim.points[0] as usize]);
    let what = format!("{} open rims that no opening allows", holes.len());
    found(Kind::Hole, holes.len(), at, what);
}

fn weights(part: &Part, has_bones: bool, mesh: &Polymesh, found: &mut Report<'_>) {
    let Some(weights) = &part.mesh.weights else {
        if has_bones && part.definition.attach.is_none() {
            let what = "it follows no bone; use rig.bind or part.set attach".to_owned();
            found(Kind::NoWeights, mesh.point_count(), None, what);
        }
        return;
    };
    let mut bare = Vec::new();
    let mut crowded = 0;
    for point in 0..mesh.point_count() {
        let total: f32 = weights.row(point).map(|(_, weight)| weight).sum();
        if (total - 1.0).abs() > 0.01 {
            bare.push(point);
        }
        crowded += usize::from(weights.row(point).len() > MOST_BONES);
    }
    let at = bare.first().map(|&point| mesh.positions[point]);
    let what = format!("the weights of {} points do not add up to one", bare.len());
    found(Kind::NoWeights, bare.len(), at, what);
    let what = format!("{crowded} points hang on more than {MOST_BONES} bones");
    found(Kind::TooManyBones, crowded, None, what);
}

fn layout(part: &Part, mesh: &Polymesh, found: &mut Report<'_>) {
    let Some(map) = part.mesh.uv_maps.first() else {
        let what = "it has no UV map; use uv.unwrap before painting".to_owned();
        found(Kind::NoUv, 1, None, what);
        return;
    };
    let values = &map.values;
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let quality = Quality::of(mesh, &faces, values);
    if quality.collapsed.len() == mesh.face_count() {
        let what = "every face has an empty place in the UV map; use uv.unwrap".to_owned();
        found(Kind::NoUv, mesh.face_count(), None, what);
        return;
    }
    let at = quality
        .collapsed
        .first()
        .map(|&face| face_middle(mesh, face));
    let what = format!(
        "{} faces have no area in the UV map",
        quality.collapsed.len()
    );
    found(Kind::BadUv, quality.collapsed.len(), at, what);
    if quality.stretch > MOST_STRETCH {
        let what = format!("the UV map stretches the surface {:.1}×", quality.stretch);
        found(Kind::BadUv, 1, None, what);
    }
}
