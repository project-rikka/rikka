use animator_geometry::{Filter, PosedMesh};
use rikka_model_core::glam::{Mat4, Vec3};
use rikka_model_core::{Bounds, Instance};
use rikka_physics_tailor::Obstacles;

pub(crate) const MOST_OBSTACLES: usize = 40_000;

pub fn gather(instance: &Instance, region: &Bounds, obstacles: &mut Obstacles) {
    let model = instance.model();
    let posed = PosedMesh::new(instance, Filter::All);
    for triangle in posed.triangles() {
        let at = posed.corners(triangle);
        if !Bounds::from_points(at).overlaps(region, 0.0) {
            continue;
        }
        obstacles.add(at);
        if triangle
            .material
            .is_some_and(|material| model.material(material).double_sided)
        {
            obstacles.add([at[0], at[2], at[1]]);
        }
    }
}

#[must_use]
pub(crate) fn cropped(
    obstacles: &Obstacles,
    region: &Bounds,
    centre: Vec3,
    most: usize,
) -> Obstacles {
    let mut kept: Vec<(f32, [Vec3; 3])> = obstacles
        .triangles
        .iter()
        .map(|triangle| triangle.map(|corner| obstacles.positions[corner as usize]))
        .filter(|at| Bounds::from_points(*at).overlaps(region, 0.0))
        .map(|at| ((at[0] + at[1] + at[2]).distance_squared(centre * 3.0), at))
        .collect();
    if kept.len() > most {
        kept.select_nth_unstable_by(most, |a, b| a.0.total_cmp(&b.0));
        kept.truncate(most);
    }
    let mut out = Obstacles::default();
    for (_, at) in kept {
        out.add(at);
    }
    out
}

#[must_use]
pub(crate) fn localized(obstacles: &Obstacles, world: Mat4) -> Obstacles {
    let local = world.inverse();
    Obstacles {
        positions: obstacles
            .positions
            .iter()
            .map(|at| local.transform_point3(*at))
            .collect(),
        triangles: obstacles.triangles.clone(),
    }
}

#[must_use]
pub(crate) fn surface_under(obstacles: &Obstacles, x: f32, z: f32, ceiling: f32) -> Option<f32> {
    obstacles
        .triangles
        .iter()
        .filter_map(|triangle| {
            let [a, b, c] = triangle.map(|corner| obstacles.positions[corner as usize]);
            height_at(a, b, c, x, z)
        })
        .filter(|height| *height <= ceiling)
        .reduce(f32::max)
}

fn height_at(a: Vec3, b: Vec3, c: Vec3, x: f32, z: f32) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let area = ab.x * ac.z - ab.z * ac.x;
    if area.abs() < 1e-12 {
        return None;
    }
    let (px, pz) = (x - a.x, z - a.z);
    let u = (px * ac.z - pz * ac.x) / area;
    let v = (ab.x * pz - ab.z * px) / area;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(a.y + ab.y * u + ac.y * v)
}
