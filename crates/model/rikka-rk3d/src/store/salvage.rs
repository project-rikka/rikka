use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;

use rikka_strict_zip::Recovered;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::encode::FORMAT;
use super::files::{MaterialsFile, ModelFile, PartFile};
use super::layout::{self, Place};
use super::shared::{self, Supply};
use crate::array::{Array, Element};
use crate::digest::{Digest, ModelId};
use crate::document::{
    Document, Image, Material, Materials, MeshPlace, ModelInfo, ModelKind, Outfit, Part,
};
use crate::error::{Error, Result};
use crate::json;
use crate::key::Key;
use crate::mesh::{self, ArrayReader};
use crate::reference::{Owner, PartRef, Scope};
use crate::validate::Index;
use crate::visit::{self, ElementKind, Reference};

/// What became of an entry of a damaged file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    /// The bytes have the hash the model lists.
    Verified,
    /// The bytes have their checksum, but no list of hashes is left to compare them with or it
    /// says something else.
    Unverified,
    Lost,
}

/// What is left of a damaged file. It is not a document until [`Salvaged::rebuild`] has
/// dropped everything that depends on what is lost.
#[derive(Clone, Debug)]
pub struct Salvaged {
    conditions: BTreeMap<String, Condition>,
    contents: BTreeMap<String, Vec<u8>>,
    info: Option<ModelInfo>,
}

impl Salvaged {
    /// Reads whatever a damaged file still holds.
    pub fn open(path: impl AsRef<Path>) -> Result<Salvaged> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Salvaged::from_bytes(&bytes))
    }

    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Salvaged {
        let Recovered { mut intact, lost } = rikka_strict_zip::salvage(bytes);
        intact.remove(rikka_strict_zip::MEDIA_TYPE_ENTRY);
        let model: Option<ModelFile> = intact
            .remove(layout::MODEL)
            .and_then(|bytes| FORMAT.decode(&bytes).ok());
        let listed = model
            .as_ref()
            .map(|model| model.entries.clone())
            .unwrap_or_default();
        let conditions = intact
            .iter()
            .map(|(name, bytes)| {
                let is_verified = listed.get(name) == Some(&Digest::from_bytes(bytes));
                let condition = match is_verified {
                    true => Condition::Verified,
                    false => Condition::Unverified,
                };
                (name.clone(), condition)
            })
            .chain(
                listed
                    .keys()
                    .chain(&lost)
                    .filter(|name| !intact.contains_key(*name))
                    .map(|name| (name.clone(), Condition::Lost)),
            )
            .collect();
        Salvaged {
            conditions,
            contents: intact,
            info: model.map(|model| model.model),
        }
    }

    /// The condition of every entry that is there or should be.
    #[must_use]
    pub fn conditions(&self) -> &BTreeMap<String, Condition> {
        &self.conditions
    }

    /// Builds a document from what is left and names what had to be dropped.
    pub fn rebuild(self) -> Result<(Document, Vec<String>)> {
        let dropped = self
            .conditions
            .iter()
            .filter(|(_, condition)| **condition == Condition::Lost)
            .map(|(name, _)| name.clone())
            .collect();
        let info = match self.info {
            Some(info) => info,
            None => ModelInfo::new(
                ModelId::random()
                    .map_err(|error| Error::entry(layout::MODEL, error.to_string()))?,
                ModelKind::Character,
                "",
            ),
        };
        let mut remains = Remains {
            contents: self.contents,
            dropped,
        };
        let mut document = remains.document(info);
        let mut dropped = remains.dropped;
        prune(&mut document, &mut dropped);
        dropped.sort_unstable();
        dropped.dedup();
        document.require_valid()?;
        Ok((document, dropped))
    }
}

struct Remains {
    contents: BTreeMap<String, Vec<u8>>,
    dropped: Vec<String>,
}

impl Supply for Remains {
    type Error = Infallible;

    fn paths(&self) -> Vec<String> {
        self.contents.keys().cloned().collect()
    }

    fn take<T: DeserializeOwned + Serialize>(
        &mut self,
        path: &str,
    ) -> Result<Option<T>, Infallible> {
        Ok(self.contents.remove(path).and_then(|bytes| {
            json::decode(&bytes)
                .inspect_err(|_| self.dropped.push(path.to_owned()))
                .ok()
        }))
    }

    fn needed<T: DeserializeOwned + Serialize + Default>(
        &mut self,
        path: &str,
    ) -> Result<T, Infallible> {
        self.take(path).map(Option::unwrap_or_default)
    }
}

impl Remains {
    fn document(&mut self, info: ModelInfo) -> Document {
        let Ok(mut document) = shared::take_all(info, self);
        for name in self.paths() {
            let Some(Place::Part(place)) = layout::place(&name) else {
                continue;
            };
            if let Owner::Outfit(outfit) = &place.owner
                && !document.outfits.contains_key(outfit)
            {
                document.outfits.insert(outfit.clone(), Outfit::default());
            }
            let Ok(file) = self.take::<PartFile>(&name);
            match file.and_then(|file| self.part(&place, file)) {
                Some(part) => document.insert_part(&place, Arc::new(part)),
                None => self.dropped.push(name),
            }
        }
        for owner in document.owners().collect::<Vec<_>>() {
            let materials = self.materials(&owner);
            if let Some(held) = document.materials_mut(&owner) {
                *held = materials;
            }
        }
        document
    }

    fn part(&self, place: &PartRef, file: PartFile) -> Option<Part> {
        let read = |at: MeshPlace, header: mesh::MeshHeader| {
            let mut arrays = RemainingArrays {
                contents: &self.contents,
                place,
                mesh: at,
            };
            let mesh = header.read(&mut arrays).ok()?;
            let mut sound = true;
            mesh::check(&mesh, &mut |_, _| sound = false);
            sound.then_some(mesh)
        };
        let mesh = read(MeshPlace::Shown, file.mesh)?;
        let construction = file.construction.and_then(|construction| {
            let cage = read(MeshPlace::Cage, construction.cage.clone())?;
            Some(construction.with_cage(cage))
        });
        let levels = file
            .levels
            .into_iter()
            .filter_map(|(level, header)| {
                let mesh = read(MeshPlace::Level(level.clone()), header)?;
                Some((level, mesh))
            })
            .collect();
        Some(Part {
            definition: file.part,
            mesh,
            construction,
            levels,
        })
    }

    fn materials(&mut self, owner: &Owner) -> Materials {
        let Ok(Some(file)) = self.take::<MaterialsFile>(&layout::materials(owner)) else {
            return Materials::default();
        };
        Materials {
            images: file
                .images
                .into_iter()
                .filter_map(|(key, header)| {
                    let path = layout::image(owner, &key, header.format);
                    let bytes = self.contents.remove(&path)?;
                    let image = Image {
                        name: header.name,
                        format: header.format,
                        bytes: bytes.into(),
                    };
                    Some((key, image))
                })
                .collect(),
            materials: file.materials,
        }
    }
}

struct RemainingArrays<'a> {
    contents: &'a BTreeMap<String, Vec<u8>>,
    place: &'a PartRef,
    mesh: MeshPlace,
}

impl ArrayReader for RemainingArrays<'_> {
    type Error = ();

    fn read<T: Element>(&mut self, name: &str, count: u32) -> Result<Array<T>, ()> {
        if count == 0 {
            return Ok(Array::new());
        }
        let name = layout::array(self.place, &self.mesh, name);
        let bytes = self.contents.get(&name).ok_or(())?;
        match bytes.len() as u64 == u64::from(count) * size_of::<T>() as u64 {
            true => Array::from_bytes(bytes, Digest::from_bytes(bytes)).ok_or(()),
            false => Err(()),
        }
    }

    fn mismatch(&self) {}
}

pub(crate) fn prune(document: &mut Document, dropped: &mut Vec<String>) {
    stand_in_materials(document);
    loop {
        let index = Index::new(document);
        let mut removed = false;
        visit::visit(document, &mut |site, reference| {
            let is_kept = index.resolves(&site.home, &reference);
            if !is_kept {
                removed = true;
                dropped.push(match site.subject.is_empty() {
                    true => site.document.clone(),
                    false => format!("{} {}", site.document, site.subject),
                });
            }
            is_kept
        });
        if !removed {
            return;
        }
    }
}

fn stand_in_materials(document: &mut Document) {
    let mut wanted: BTreeSet<(Owner, Key)> = BTreeSet::new();
    let index = Index::new(document);
    visit::visit(&mut document.clone(), &mut |site, reference| {
        if let (Scope::Part(_), Reference::Element(ElementKind::Material, material)) =
            (&site.home, &reference)
            && let Scope::Owner(owner) = &material.scope
            && !index.holds(ElementKind::Material, material)
        {
            wanted.insert((owner.clone(), material.key.clone()));
        }
        true
    });
    for (owner, key) in wanted {
        if let Some(held) = document.materials_mut(&owner) {
            let material = Material::new(key.as_str());
            held.materials.insert(key, material);
        }
    }
}
