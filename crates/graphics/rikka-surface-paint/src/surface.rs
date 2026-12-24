use glam::{Vec2, Vec3};
use rikka_spatial::{Culling, Ray, TriangleBvh};

use crate::canvas::Canvas;

const ABOVE: f32 = 1.0;

/// Where something touches the surface of a painting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    /// The triangle it is on.
    pub(crate) facet: u32,
}

/// The surface a painting covers, for finding places on it.
#[derive(Debug)]
pub struct Surface {
    canvas: Canvas,
    body: Option<TriangleBvh>,
    map: Option<TriangleBvh>,
}

impl Surface {
    #[must_use]
    pub fn new(canvas: Canvas) -> Surface {
        let facets = canvas.triangles.iter();
        let body = TriangleBvh::from_triangles(facets.clone().map(|facet| facet.positions));
        let flat = facets.map(|facet| facet.uvs.map(|uv| uv.extend(0.0)));
        Surface {
            body: body.ok(),
            map: TriangleBvh::from_triangles(flat).ok(),
            canvas,
        }
    }

    fn spot(&self, facet: u32, shares: Vec3) -> Spot {
        let held = &self.canvas.triangles[facet as usize];
        let mix =
            |values: [Vec3; 3]| values[0] * shares.x + values[1] * shares.y + values[2] * shares.z;
        Spot {
            at: mix(held.positions),
            normal: mix(held.normals).normalize_or(Vec3::Y),
            uv: mix(held.uvs.map(|uv| uv.extend(0.0))).truncate(),
            facet,
        }
    }

    /// Where a ray meets the surface first.
    #[must_use]
    pub fn hit(&self, ray: &Ray) -> Option<Spot> {
        let tree = self.body.as_ref()?;
        let hit = tree.ray_cast(ray, f32::INFINITY, Culling::None)?;
        Some(self.spot(hit.triangle, hit.barycentric))
    }

    /// What lies at a place of the UV map.
    #[must_use]
    pub fn at_uv(&self, uv: Vec2) -> Option<Spot> {
        let ray = Ray::new(uv.extend(ABOVE), Vec3::NEG_Z)?;
        let hit = self
            .map
            .as_ref()?
            .ray_cast(&ray, f32::INFINITY, Culling::None)?;
        Some(self.spot(hit.triangle, hit.barycentric))
    }

    /// How long a metre of the surface is in the UV map around a spot.
    #[must_use]
    pub fn density(&self, spot: &Spot) -> f32 {
        let facet = &self.canvas.triangles[spot.facet as usize];
        let [a, b, c] = facet.positions;
        let surface = (b - a).cross(c - a).length();
        let [a, b, c] = facet.uvs;
        let mapped = (b - a).perp_dot(c - a).abs();
        (mapped / surface.max(1e-20)).sqrt()
    }
}
