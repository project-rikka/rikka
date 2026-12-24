use glam::{Quat, Vec3};
use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

use crate::chains::Chain;
use crate::error::{Error, Result};
use crate::rework::{NewCorner, Rework, Reworked};

/// How far a region is raised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Raise {
    Along(Vec3),
    /// Along the normals, keeping walls evenly thick.
    Normals(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    pub raise: Raise,
    pub steps: u32,
    /// The size at the end, around the middle of what grows.
    pub scale: f32,
    /// The turn at the end, around the middle of what grows.
    pub turn: Quat,
    /// Raises every face by itself.
    pub individual: bool,
}

impl Growth {
    #[must_use]
    pub fn new(raise: Raise) -> Growth {
        Growth {
            raise,
            steps: 1,
            scale: 1.0,
            turn: Quat::IDENTITY,
            individual: false,
        }
    }
}

struct Regions {
    of_face: Vec<Option<u32>>,
    count: u32,
}

impl Regions {
    fn new(mesh: &Polymesh, faces: &[u32], individual: bool) -> Result<Regions> {
        if faces.is_empty() {
            return Err(Error::Nothing);
        }
        let mut of_face = vec![None; mesh.face_count()];
        for (index, &face) in faces.iter().enumerate() {
            of_face[face as usize] = Some(if individual { index as u32 } else { 0 });
        }
        Ok(Regions {
            of_face,
            count: if individual { faces.len() as u32 } else { 1 },
        })
    }

    fn rim_corners(&self, mesh: &Polymesh) -> Vec<bool> {
        let owners = mesh.corner_faces();
        let edge_corners = mesh.edge_corners();
        (0..mesh.corner_count())
            .map(|corner| {
                let own = self.of_face[owners[corner] as usize];
                own.is_some()
                    && !edge_corners
                        .get(mesh.corner_edges[corner] as usize)
                        .iter()
                        .any(|&other| {
                            other as usize != corner
                                && self.of_face[owners[other as usize] as usize] == own
                        })
            })
            .collect()
    }
}

type Place<'a> = dyn Fn(u32, u32, u32) -> Vec3 + 'a;

fn raised(mesh: &Polymesh, regions: &Regions, steps: u32, place: &Place<'_>) -> Reworked {
    let is_rim = regions.rim_corners(mesh);
    let mut on_rim: FxHashMap<(u32, u32), Vec<u32>> = FxHashMap::default();
    let mut used_outside = vec![false; mesh.point_count()];
    let mut rework = Rework::new(mesh.clone());
    for (face, &region) in regions.of_face.iter().enumerate() {
        for corner in mesh.face(face) {
            let point = mesh.corner_verts[corner];
            match region {
                None => used_outside[point as usize] = true,
                Some(region) if is_rim[corner] => {
                    for end in [corner, mesh.next_corner(face, corner)] {
                        on_rim.entry((region, mesh.corner_verts[end])).or_default();
                    }
                }
                Some(_) => {}
            }
        }
    }
    let mut keys: Vec<(u32, u32)> = on_rim.keys().copied().collect();
    keys.sort_unstable();
    for (region, point) in keys {
        let layers = (1..=steps)
            .map(|step| rework.point_like(point, place(region, point, step)))
            .collect();
        on_rim.insert((region, point), layers);
    }
    let mut inner: FxHashMap<(u32, u32), u32> = FxHashMap::default();
    for (face, &region) in regions.of_face.iter().enumerate() {
        let Some(region) = region else {
            continue;
        };
        for corner in mesh.face(face) {
            let point = mesh.corner_verts[corner];
            if let Some(layers) = on_rim.get(&(region, point)) {
                rework.retarget(corner, layers[layers.len() - 1]);
                continue;
            }
            let position = place(region, point, steps);
            let target = *inner.entry((region, point)).or_insert_with(|| {
                match used_outside[point as usize] {
                    true => rework.point_like(point, position),
                    false => {
                        rework.move_point(point, position);
                        point
                    }
                }
            });
            rework.retarget(corner, target);
        }
        for corner in mesh.face(face).filter(|&corner| is_rim[corner]) {
            let next = mesh.next_corner(face, corner);
            let (a, b) = (mesh.corner_verts[corner], mesh.corner_verts[next]);
            let layer = |point: u32, step: usize| match step {
                0 => point,
                _ => on_rim[&(region, point)][step - 1],
            };
            for step in 0..steps as usize {
                rework.add_face(
                    Some(face),
                    vec![
                        NewCorner::like(layer(a, step), corner),
                        NewCorner::like(layer(b, step), next),
                        NewCorner::like(layer(b, step + 1), next),
                        NewCorner::like(layer(a, step + 1), corner),
                    ],
                );
            }
        }
    }
    rework.finish()
}

fn region_normals(mesh: &Polymesh, regions: &Regions) -> FxHashMap<(u32, u32), Vec3> {
    let mut around: FxHashMap<(u32, u32), Vec<Vec3>> = FxHashMap::default();
    for (face, &region) in regions.of_face.iter().enumerate() {
        let Some(region) = region else {
            continue;
        };
        let normal = mesh.face_normal(face);
        for &point in mesh.face_verts(face) {
            around.entry((region, point)).or_default().push(normal);
        }
    }
    around
        .into_iter()
        .map(|(key, normals)| {
            let middle = normals.iter().copied().sum::<Vec3>().normalize_or_zero();
            let slant = normals
                .iter()
                .map(|normal| normal.dot(middle))
                .fold(1.0f32, f32::min);
            (key, middle / slant.max(0.25))
        })
        .collect()
}

fn middles(mesh: &Polymesh, regions: &Regions) -> Vec<Vec3> {
    let mut sums = vec![(Vec3::ZERO, 0.0f32); regions.count as usize];
    for (face, &region) in regions.of_face.iter().enumerate() {
        if let Some(region) = region {
            for &point in mesh.face_verts(face) {
                let sum = &mut sums[region as usize];
                sum.0 += mesh.positions[point as usize];
                sum.1 += 1.0;
            }
        }
    }
    sums.into_iter()
        .map(|(sum, count)| sum / count.max(1.0))
        .collect()
}

fn grown(position: Vec3, middle: Vec3, offset: Vec3, share: f32, growth: &Growth) -> Vec3 {
    let scale = 1.0 + (growth.scale - 1.0) * share;
    let turn = Quat::IDENTITY.slerp(growth.turn, share);
    middle + turn * ((position - middle) * scale) + offset * share
}

/// Raises faces and walls the gap to where they were.
pub fn extrude_faces(mesh: &Polymesh, faces: &[u32], growth: &Growth) -> Result<Reworked> {
    let regions = Regions::new(mesh, faces, growth.individual)?;
    let normals = region_normals(mesh, &regions);
    let middles = middles(mesh, &regions);
    let steps = growth.steps.max(1);
    Ok(raised(mesh, &regions, steps, &|region, point, step| {
        let offset = match growth.raise {
            Raise::Along(offset) => offset,
            Raise::Normals(height) => {
                normals.get(&(region, point)).copied().unwrap_or(Vec3::ZERO) * height
            }
        };
        grown(
            mesh.positions[point as usize],
            middles[region as usize],
            offset,
            step as f32 / steps as f32,
            growth,
        )
    }))
}

/// Draws the rim of a region inwards by `width`, and moves it along the normals by `depth`.
pub fn inset_faces(
    mesh: &Polymesh,
    faces: &[u32],
    width: f32,
    depth: f32,
    individual: bool,
) -> Result<Reworked> {
    let regions = Regions::new(mesh, faces, individual)?;
    let normals = region_normals(mesh, &regions);
    let is_rim = regions.rim_corners(mesh);
    let mut inwards: FxHashMap<(u32, u32), Vec<Vec3>> = FxHashMap::default();
    for (face, &region) in regions.of_face.iter().enumerate() {
        let Some(region) = region else {
            continue;
        };
        let normal = mesh.face_normal(face);
        for corner in mesh.face(face).filter(|&corner| is_rim[corner]) {
            let next = mesh.next_corner(face, corner);
            let (a, b) = (mesh.corner_verts[corner], mesh.corner_verts[next]);
            let along = mesh.positions[b as usize] - mesh.positions[a as usize];
            let inward = normal.cross(along).normalize_or_zero();
            for point in [a, b] {
                inwards.entry((region, point)).or_default().push(inward);
            }
        }
    }
    Ok(raised(mesh, &regions, 1, &|region, point, _| {
        let key = (region, point);
        let inward = inwards.get(&key).map_or(Vec3::ZERO, |inwards| {
            let sum: Vec3 = inwards.iter().copied().sum();
            let share = inwards
                .first()
                .map_or(1.0, |first| first.dot(sum.normalize_or_zero()));
            sum.normalize_or_zero() / share.max(0.25)
        });
        let normal = normals.get(&key).copied().unwrap_or(Vec3::ZERO);
        mesh.positions[point as usize] + inward * width + normal * depth
    }))
}

/// Grows new faces out of an open rim. `Raise::Normals` carries on the way the surface runs.
pub fn extrude_rim(mesh: &Polymesh, rim: &Chain, growth: &Growth) -> Result<Reworked> {
    if rim.edge_count() == 0 {
        return Err(Error::Nothing);
    }
    let owners = mesh.corner_faces();
    let mut corners: FxHashMap<[u32; 2], usize> = FxHashMap::default();
    let kinds = mesh.edge_kinds();
    for corner in 0..mesh.corner_count() {
        if kinds[mesh.corner_edges[corner] as usize] == rikka_polymesh::EdgeKind::Boundary {
            let next = mesh.next_corner(owners[corner] as usize, corner);
            corners.insert([mesh.corner_verts[corner], mesh.corner_verts[next]], corner);
        }
    }
    let mut outwards: FxHashMap<u32, Vec3> = FxHashMap::default();
    let mut sides = Vec::with_capacity(rim.edge_count());
    for edge in rim.edges() {
        let corner = *corners.get(&edge).ok_or(Error::NotOnRim)?;
        let face = owners[corner] as usize;
        let along = mesh.positions[edge[1] as usize] - mesh.positions[edge[0] as usize];
        let outward = along.cross(mesh.face_normal(face)).normalize_or_zero();
        for point in edge {
            *outwards.entry(point).or_default() += outward;
        }
        sides.push((edge, corner, face));
    }
    let middle = rim
        .points
        .iter()
        .map(|&point| mesh.positions[point as usize])
        .sum::<Vec3>()
        / rim.points.len() as f32;
    let steps = growth.steps.max(1);
    let mut rework = Rework::new(mesh.clone());
    let layers: FxHashMap<u32, Vec<u32>> = rim
        .points
        .iter()
        .map(|&point| {
            let position = mesh.positions[point as usize];
            let offset = match growth.raise {
                Raise::Along(offset) => offset,
                Raise::Normals(length) => outwards[&point].normalize_or_zero() * length,
            };
            let layers = (1..=steps)
                .map(|step| {
                    let share = step as f32 / steps as f32;
                    rework.point_like(point, grown(position, middle, offset, share, growth))
                })
                .collect();
            (point, layers)
        })
        .collect();
    for ([a, b], corner, face) in sides {
        let next = mesh.next_corner(face, corner);
        let layer = |point: u32, step: usize| match step {
            0 => point,
            _ => layers[&point][step - 1],
        };
        for step in 0..steps as usize {
            rework.add_face(
                Some(face),
                vec![
                    NewCorner::like(layer(b, step), next),
                    NewCorner::like(layer(a, step), corner),
                    NewCorner::like(layer(a, step + 1), corner),
                    NewCorner::like(layer(b, step + 1), next),
                ],
            );
        }
    }
    Ok(rework.finish())
}
