use std::sync::Arc;

use glam::Mat4;
use rikka_mesh_modifiers::{Context, ObjectRef};
use rikka_polymesh::Polymesh;
use rikka_rk3d::{Document, Part, PartRef, Scope};

use crate::groups::Sides;

/// What modifiers of one part see of the others.
pub(crate) struct Surroundings<'a> {
    document: &'a Document,
    place: &'a PartRef,
    part: &'a Part,
    parts: Vec<PartRef>,
    uv_map: Option<String>,
    pub(crate) sides: Sides,
}

impl<'a> Surroundings<'a> {
    pub(crate) fn new(
        document: &'a Document,
        place: &'a PartRef,
        part: &'a Part,
        uv_map: Option<String>,
        sides: Sides,
    ) -> Surroundings<'a> {
        Surroundings {
            document,
            place,
            part,
            parts: document.parts().map(|(place, _)| place).collect(),
            uv_map,
            sides,
        }
    }

    pub(crate) fn object(&self, part: &PartRef) -> Option<ObjectRef> {
        let index = self.parts.iter().position(|known| known == part)?;
        Some(ObjectRef::new(index as u64))
    }

    /// The slot of the edited part that shows what a slot of another part shows.
    fn slots(&self, place: &PartRef, part: &Part) -> Vec<i32> {
        let slots = part.definition.materials.iter();
        slots
            .map(|slot| {
                let material = slot.material.resolved(&Scope::Part(place.clone()));
                let own = self.part.slots_showing(self.place, &material);
                own.iter().position(|shows| *shows).unwrap_or(0) as i32
            })
            .collect()
    }

    fn operand(&self, place: &PartRef) -> Option<Polymesh> {
        let part = self.document.part(place)?;
        let mut mesh = part.mesh.to_polymesh();
        mesh.clear_ids();
        mesh.shape_keys = Default::default();
        let slots = self.slots(place, part);
        for slot in mesh.material_indices_mut() {
            let known = usize::try_from(*slot).ok().and_then(|slot| slots.get(slot));
            *slot = known.copied().unwrap_or(0);
        }
        if let Some(wanted) = &self.uv_map
            && let Some(own) = mesh.uv_maps.names.first().cloned()
            && own != *wanted
            && let Some(values) = mesh.uv_map(&own).map(<[glam::Vec2]>::to_vec)
        {
            mesh.remove_attribute(&own);
            mesh.add_uv_map(wanted.clone(), values);
        }
        self.sides.code(&mut mesh);
        Some(mesh)
    }
}

impl Context for Surroundings<'_> {
    fn object_matrix(&self) -> Mat4 {
        Mat4::IDENTITY
    }

    fn material_count(&self) -> usize {
        self.part.definition.materials.len()
    }

    fn object(&self) -> Option<ObjectRef> {
        Surroundings::object(self, self.place)
    }

    fn matrix(&self, _: ObjectRef) -> Option<Mat4> {
        Some(Mat4::IDENTITY)
    }

    fn mesh(&self, object: ObjectRef) -> Option<Arc<Polymesh>> {
        let place = self.parts.get(usize::try_from(object.get()).ok()?)?;
        self.operand(place).map(Arc::new)
    }
}
