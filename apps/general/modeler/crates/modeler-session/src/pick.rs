use glam::{Vec2, Vec3};
use rikka_mesh_edit::{EdgeId, EditMesh, Element, FaceId, SelectMode, VertId};
use rikka_spatial::{
    Culling, FillRule, Ray, TriangleBvh, View, closest_points_ray_segment, point_in_polygon,
};

/// How near a click has to come, in pixels.
const REACH: f32 = 12.0;
/// How far behind the surface something may lie and still count as on it, as a share of its
/// distance.
const SLACK: f32 = 2e-3;

/// A piece of the screen, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Area {
    Box(Vec2, Vec2),
    Circle(Vec2, f32),
    Lasso(Vec<Vec2>),
}

impl Area {
    fn contains(&self, at: Vec2) -> bool {
        match self {
            Area::Box(one, other) => {
                let (low, high) = (one.min(*other), one.max(*other));
                at.cmpge(low).all() && at.cmple(high).all()
            }
            Area::Circle(middle, radius) => middle.distance(at) <= *radius,
            Area::Lasso(points) => point_in_polygon(at, points, FillRule::EvenOdd),
        }
    }
}

/// A mesh as it is seen from somewhere.
#[derive(Debug)]
pub struct Sight<'a> {
    mesh: &'a EditMesh,
    view: View,
    /// The visible surface with the face of every triangle; absent when looking through it.
    surface: Option<(TriangleBvh, Vec<FaceId>)>,
    is_through: bool,
}

impl<'a> Sight<'a> {
    /// With `through`, elements behind the surface are seen too.
    #[must_use]
    pub fn new(mesh: &'a EditMesh, view: View, through: bool) -> Sight<'a> {
        let shown = mesh.tessellate();
        let mut faces = Vec::new();
        let mut triangles = Vec::new();
        for face in mesh.faces().filter(|&face| !mesh.is_face_hidden(face)) {
            for corners in shown.face_triangles(face) {
                triangles.push(corners.map(|corner| mesh.loop_vert(corner).raw()));
                faces.push(face);
            }
        }
        let surface = match triangles.is_empty() {
            true => None,
            false => TriangleBvh::new(mesh.positions().to_vec(), triangles)
                .ok()
                .map(|tree| (tree, faces)),
        };
        Sight {
            mesh,
            view,
            surface,
            is_through: through,
        }
    }

    fn hit(&self, ray: &Ray) -> Option<(FaceId, f32)> {
        let (tree, faces) = self.surface.as_ref()?;
        let hit = tree.ray_cast(ray, f32::INFINITY, Culling::None)?;
        Some((faces[hit.triangle as usize], hit.distance))
    }

    fn sees(&self, at: Vec3) -> bool {
        if self.is_through {
            return true;
        }
        let ray = self
            .view
            .project(at)
            .and_then(|seen| self.view.pick_ray(seen.position));
        ray.is_some_and(|ray| {
            let distance = ray.origin().distance(at);
            self.hit(&ray)
                .is_none_or(|(_, hit)| hit >= distance * (1.0 - SLACK))
        })
    }

    /// The nearest of the candidates that is not behind the surface.
    fn nearest<T: Copy>(&self, mut candidates: Vec<(f32, Vec3, T)>) -> Option<T> {
        candidates.sort_by(|one, other| one.0.total_cmp(&other.0));
        candidates
            .into_iter()
            .find(|(_, at, _)| self.sees(*at))
            .map(|(_, _, found)| found)
    }

    /// The point near a place of the screen.
    #[must_use]
    pub fn vert(&self, at: Vec2) -> Option<VertId> {
        let mesh = self.mesh;
        let near = mesh.verts().filter(|&vert| !mesh.is_vert_hidden(vert));
        let near = near.filter_map(|vert| {
            let position = mesh.position(vert);
            let away = self.view.project(position)?.position.distance(at);
            (away <= REACH).then_some((away, position, vert))
        });
        self.nearest(near.collect())
    }

    /// The edge near a place of the screen, and how far along it the place lies, from 0 to 1.
    #[must_use]
    pub fn edge(&self, at: Vec2) -> Option<(EdgeId, f32)> {
        let mesh = self.mesh;
        let ray = self.view.pick_ray(at)?;
        let near = mesh.edges().filter(|&edge| !mesh.is_edge_hidden(edge));
        let near = near.filter_map(|edge| {
            let [a, b] = mesh.edge_verts(edge).map(|vert| mesh.position(vert));
            let seen = self.view.project_segment(a, b)?;
            let along = seen.end - seen.start;
            let share = (at - seen.start).dot(along) / along.length_squared().max(1e-9);
            let away = (seen.start + along * share.clamp(0.0, 1.0)).distance(at);
            if away > REACH {
                return None;
            }
            let pair = closest_points_ray_segment(&ray, f32::INFINITY, [a, b]);
            Some((away, pair.segment.point, (edge, pair.segment.parameter)))
        });
        self.nearest(near.collect())
    }

    /// The face under a place of the screen.
    #[must_use]
    pub fn face(&self, at: Vec2) -> Option<FaceId> {
        let ray = self.view.pick_ray(at)?;
        self.hit(&ray).map(|(face, _)| face)
    }

    /// What a click means while these kinds of elements are picked.
    #[must_use]
    pub fn element(&self, at: Vec2, mode: SelectMode) -> Option<Element> {
        let vert = || self.vert(at).map(Element::Vert);
        let edge = || self.edge(at).map(|(edge, _)| Element::Edge(edge));
        let face = || self.face(at).map(Element::Face);
        let wanted = |kind: SelectMode| mode.contains(kind);
        None.or_else(|| wanted(SelectMode::VERT).then(vert).flatten())
            .or_else(|| wanted(SelectMode::EDGE).then(edge).flatten())
            .or_else(|| wanted(SelectMode::FACE).then(face).flatten())
    }

    /// Everything of the picked kinds inside an area: points, edges with both ends in it, and
    /// faces whose middle is.
    #[must_use]
    pub fn within(&self, area: &Area, mode: SelectMode) -> Vec<Element> {
        let mesh = self.mesh;
        let holds = |at: Vec3| {
            let seen = self.view.project(at);
            seen.is_some_and(|seen| area.contains(seen.position)) && self.sees(at)
        };
        let is_in: Vec<bool> = mesh
            .verts()
            .map(|vert| !mesh.is_vert_hidden(vert) && holds(mesh.position(vert)))
            .collect();
        let mut found = Vec::new();
        if mode.contains(SelectMode::VERT) {
            let verts = mesh.verts().filter(|vert| is_in[vert.index()]);
            found.extend(verts.map(Element::Vert));
        }
        if mode.contains(SelectMode::EDGE) {
            let edges = mesh.edges().filter(|&edge| {
                !mesh.is_edge_hidden(edge)
                    && mesh.edge_verts(edge).iter().all(|vert| is_in[vert.index()])
            });
            found.extend(edges.map(Element::Edge));
        }
        if mode.contains(SelectMode::FACE) {
            let faces = mesh.faces().filter(|&face| {
                let corners = mesh.face_verts_vec(face);
                let middle: Vec3 = corners.iter().map(|&vert| mesh.position(vert)).sum();
                !mesh.is_face_hidden(face) && holds(middle / corners.len() as f32)
            });
            found.extend(faces.map(Element::Face));
        }
        found
    }
}
