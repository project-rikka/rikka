use rikka_model_core::{MaterialId, Model};

use crate::outfit::Outfit;
use rikka_model_core::PartSlot;

#[derive(Clone, Debug, PartialEq)]
pub struct Garment {
    pub name: String,
    pub aliases: Vec<String>,
    pub guess: PartSlot,
    pub materials: Vec<MaterialId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part<'a> {
    pub slot: PartSlot,
    pub garments: Vec<&'a Garment>,
}

impl Part<'_> {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.garments.iter().map(|garment| garment.name.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wardrobe {
    garments: Vec<Garment>,
}

impl Wardrobe {
    #[must_use]
    pub fn from_model(model: &Model) -> Self {
        let aliases = model.material_aliases();
        let mut garments: Vec<Garment> = Vec::new();
        for (index, material) in model.materials.iter().enumerate() {
            let id = MaterialId(index as u32);
            let name = match material.name.trim() {
                "" => format!("#{index}"),
                name => name.to_owned(),
            };
            if let Some(garment) = garments.iter_mut().find(|garment| garment.name == name) {
                garment.materials.push(id);
                continue;
            }
            let aliases: Vec<String> = aliases
                .iter()
                .filter(|alias| alias.material == id && !alias.name.trim().is_empty())
                .map(|alias| alias.name.clone())
                .collect();
            let guess = PartSlot::guess(
                std::iter::once(name.as_str()).chain(aliases.iter().map(String::as_str)),
            );
            garments.push(Garment {
                name,
                aliases,
                guess,
                materials: vec![id],
            });
        }
        Self { garments }
    }

    #[must_use]
    pub fn garments(&self) -> &[Garment] {
        &self.garments
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.garments.is_empty()
    }

    #[must_use]
    pub fn garment(&self, name: &str) -> Option<&Garment> {
        self.garments.iter().find(|garment| garment.name == name)
    }

    #[must_use]
    pub fn slot_of(&self, garment: &Garment, outfit: &Outfit) -> PartSlot {
        outfit.assigned(&garment.name).unwrap_or(garment.guess)
    }

    #[must_use]
    pub fn parts<'a>(&'a self, outfit: &Outfit) -> Vec<Part<'a>> {
        PartSlot::ALL
            .into_iter()
            .map(|slot| Part {
                slot,
                garments: self
                    .garments
                    .iter()
                    .filter(|garment| self.slot_of(garment, outfit) == slot)
                    .collect(),
            })
            .filter(|part| !part.garments.is_empty())
            .collect()
    }

    #[must_use]
    pub fn names_in(&self, outfit: &Outfit, slot: PartSlot) -> Vec<&str> {
        self.garments
            .iter()
            .filter(|garment| self.slot_of(garment, outfit) == slot)
            .map(|garment| garment.name.as_str())
            .collect()
    }

    pub fn materials<'a>(
        &'a self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> impl Iterator<Item = MaterialId> {
        names
            .into_iter()
            .filter_map(|name| self.garment(name))
            .flat_map(|garment| garment.materials.iter().copied())
    }

    pub fn hidden_at(&self, outfit: &Outfit, frame: f32, hidden: &mut Vec<MaterialId>) {
        hidden.clear();
        if outfit.is_empty() {
            return;
        }
        hidden.extend(
            self.garments
                .iter()
                .filter(|garment| !outfit.is_shown(&garment.name, frame))
                .flat_map(|garment| garment.materials.iter().copied()),
        );
    }

    #[must_use]
    pub fn absent(&self, outfit: &Outfit) -> Vec<MaterialId> {
        let mut absent: Vec<MaterialId> = self.materials(outfit.absent()).collect();
        absent.sort_unstable();
        absent
    }
}

#[must_use]
pub fn undressed(model: &Model, absent: &[MaterialId]) -> Model {
    let mut undressed = model.clone();
    for submesh in undressed
        .meshes
        .iter_mut()
        .flat_map(|mesh| mesh.submeshes.iter_mut())
        .filter(|submesh| {
            submesh
                .material
                .is_some_and(|material| absent.contains(&material))
        })
    {
        submesh.index_count = 0;
    }
    undressed
}
