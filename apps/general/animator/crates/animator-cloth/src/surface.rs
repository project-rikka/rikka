use animator_geometry::{Filter, PosedMesh, Ray, RestPose};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{Instance, Model};
use rikka_physics_tailor::VertexKey;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub point: Vec3,
    pub distance: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    posed: PosedMesh,
}

impl Surface {
    #[must_use]
    pub fn from_instance(instance: &Instance) -> Surface {
        Surface {
            posed: PosedMesh::new(instance, Filter::All),
        }
    }

    #[must_use]
    pub fn rest(model: &Model) -> Surface {
        Surface {
            posed: PosedMesh::new(&RestPose::new(model), Filter::All),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.posed.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.posed.is_empty()
    }

    #[must_use]
    pub fn key(&self, index: usize) -> Option<VertexKey> {
        let (node, vertex) = self.posed.sources().get(index)?;
        Some(VertexKey::new(*node, *vertex))
    }

    #[must_use]
    pub fn points(&self) -> &[Vec3] {
        self.posed.points()
    }

    #[must_use]
    pub fn normals(&self) -> &[Vec3] {
        self.posed.normals()
    }

    #[must_use]
    pub fn cast(&self, origin: Vec3, direction: Vec3) -> Option<Hit> {
        self.posed.cast(&Ray { origin, direction }).map(|hit| Hit {
            point: hit.point,
            distance: hit.distance,
        })
    }

    pub fn vertices_near(
        &self,
        centre: Vec3,
        radius: f32,
    ) -> impl Iterator<Item = (usize, f32)> + '_ {
        let reach = radius.max(f32::EPSILON);
        self.posed
            .points()
            .iter()
            .enumerate()
            .filter_map(move |(index, point)| {
                let away = point.distance(centre) / reach;
                (away <= 1.0).then(|| (index, falloff(away)))
            })
    }
}

fn falloff(away: f32) -> f32 {
    let falloff = 1.0 - away * away;
    falloff * falloff
}
