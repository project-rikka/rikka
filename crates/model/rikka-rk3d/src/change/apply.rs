use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::tree::{self, Trees};
use super::{Changes, ImageChange, MeshChange, Rename, table};
use crate::document::{Document, Image, Materials, MeshPlace, Part};
use crate::edit::EditError;
use crate::error::Error;
use crate::mesh::MeshHeader;
use crate::reference::{Owner, PartRef};
use crate::store::shared::{self, Supply};
use crate::store::{MaterialsFile, PartFile, layout};

/// Why changes do not fit a document. Nothing is applied then.
#[derive(Debug, thiserror::Error)]
pub enum PatchError {
    #[error("{place} is not what the change starts from")]
    Conflict { place: String },
    #[error("{place} would be left broken: {reason}")]
    Incomplete { place: String, reason: String },
    #[error(transparent)]
    Rename(#[from] EditError),
    #[error(transparent)]
    Document(#[from] Error),
}

impl Document {
    /// Applies changes made to another version. Everything they touch must still have the value
    /// they start from; the rest may differ.
    pub fn apply(&self, changes: &Changes) -> Result<Document, PatchError> {
        let renamed;
        let base = match changes.renames.is_empty() {
            true => self,
            false => {
                renamed = renamed_copy(self, &changes.renames)?;
                &renamed
            }
        };
        let mut trees = tree::documents(base)?;
        tree::apply(&mut trees, &changes.documents)?;
        let mut patch = Patch {
            base,
            trees,
            meshes: changes
                .meshes
                .iter()
                .map(|change| ((change.part.clone(), change.mesh.clone()), change))
                .collect(),
        };
        let patched = patch.document(&changes.images)?;
        for ((part, at), change) in &patch.meshes {
            let held = base.part(part).and_then(|held| held.mesh_at(at));
            if !held.is_some_and(|mesh| table::is_removed(mesh, change)) {
                return Err(PatchError::Conflict {
                    place: layout::part(part),
                });
            }
        }
        patched.require_valid()?;
        Ok(patched)
    }
}

fn renamed_copy(document: &Document, renames: &[Rename]) -> Result<Document, PatchError> {
    let mut copy = document.clone();
    for rename in renames {
        match rename {
            Rename::Outfit { from, to } => copy.rename_outfit(from, to.clone())?,
            Rename::Part { from, to } => copy.rename_part(from, to.part.clone())?,
            Rename::Element { names, from, to } => {
                copy.rename_element(*names, from, to.key.clone())?
            }
        };
    }
    Ok(copy)
}

struct Patch<'a> {
    base: &'a Document,
    trees: Trees,
    meshes: BTreeMap<(PartRef, MeshPlace), &'a MeshChange>,
}

impl Supply for Patch<'_> {
    type Error = PatchError;

    fn paths(&self) -> Vec<String> {
        self.trees.keys().cloned().collect()
    }

    fn take<T: DeserializeOwned + Serialize>(
        &mut self,
        path: &str,
    ) -> Result<Option<T>, PatchError> {
        self.trees
            .remove(path)
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| PatchError::Incomplete {
                place: path.to_owned(),
                reason: error.to_string(),
            })
    }

    fn needed<T: DeserializeOwned + Serialize + Default>(
        &mut self,
        path: &str,
    ) -> Result<T, PatchError> {
        self.require(path)
    }
}

impl Patch<'_> {
    fn require<T: DeserializeOwned + Serialize>(&mut self, path: &str) -> Result<T, PatchError> {
        self.take(path)?.ok_or_else(|| PatchError::Incomplete {
            place: path.to_owned(),
            reason: "the document is gone".to_owned(),
        })
    }

    fn document(&mut self, images: &[ImageChange]) -> Result<Document, PatchError> {
        let info = self.require(layout::MODEL)?;
        let mut document = shared::take_all(info, self)?;
        for owner in document.owners().collect::<Vec<_>>() {
            let materials = self.materials(&owner, images)?;
            if let Some(held) = document.materials_mut(&owner) {
                *held = materials;
            }
        }
        for (path, place) in tree::part_paths(&self.trees) {
            let part = self.part(&path, &place)?;
            if document.parts_of(&place.owner).is_none() {
                return Err(PatchError::Incomplete {
                    place: path,
                    reason: "its outfit is gone".to_owned(),
                });
            }
            document.insert_part(&place, part);
        }
        Ok(document)
    }

    fn materials(
        &mut self,
        owner: &Owner,
        images: &[ImageChange],
    ) -> Result<Materials, PatchError> {
        let path = layout::materials(owner);
        let Some(file) = self.take::<MaterialsFile>(&path)? else {
            return Ok(Materials::default());
        };
        let held = self.base.materials_of(owner);
        let mut result = Materials {
            images: BTreeMap::new(),
            materials: file.materials,
        };
        for (key, header) in file.images {
            let before = held.and_then(|held| held.images.get(&key));
            let change = images
                .iter()
                .find(|change| change.owner == *owner && change.image == key);
            let bytes = match change {
                None => before.map(|image| Arc::clone(&image.bytes)),
                Some(change) => {
                    if before.map(|image| &image.bytes) != change.before.as_ref() {
                        return Err(PatchError::Conflict {
                            place: layout::image(owner, &key, header.format),
                        });
                    }
                    change.after.clone()
                }
            };
            let Some(bytes) = bytes else {
                return Err(PatchError::Incomplete {
                    place: layout::image(owner, &key, header.format),
                    reason: "the image is gone".to_owned(),
                });
            };
            result.images.insert(
                key,
                Image {
                    name: header.name,
                    format: header.format,
                    bytes,
                },
            );
        }
        Ok(result)
    }

    fn part(&mut self, path: &str, place: &PartRef) -> Result<Arc<Part>, PatchError> {
        let file: PartFile = self.require(path)?;
        let base = self.base;
        let held = base
            .parts_of(&place.owner)
            .and_then(|parts| parts.get(&place.part));
        let has_change = self.meshes.keys().any(|(part, _)| part == place);
        if let Some(held) = held
            && !has_change
        {
            let unchanged = PartFile::from_part(held).without_counts();
            if unchanged.has_meshes_of(&file) {
                let mut part = held.as_ref().clone();
                part.definition = file.part;
                if let (Some(construction), Some(file)) =
                    (&mut part.construction, file.construction)
                {
                    construction.modifiers = file.modifiers;
                    construction.built = file.built;
                }
                return Ok(Arc::new(part));
            }
        }
        let mut mesh = |at: MeshPlace, header: MeshHeader| {
            let held = held.and_then(|part| part.mesh_at(&at));
            let change = self.meshes.remove(&(place.clone(), at.clone()));
            table::patched(held, header, change, path)
        };
        let shown = mesh(MeshPlace::Shown, file.mesh)?;
        let construction = match file.construction {
            Some(construction) => {
                let cage = mesh(MeshPlace::Cage, construction.cage.clone())?;
                Some(construction.with_cage(cage))
            }
            None => None,
        };
        let levels = file
            .levels
            .into_iter()
            .map(|(level, header)| {
                let mesh = mesh(MeshPlace::Level(level.clone()), header)?;
                Ok((level, mesh))
            })
            .collect::<Result<_, PatchError>>()?;
        Ok(Arc::new(Part {
            definition: file.part,
            mesh: shown,
            construction,
            levels,
        }))
    }
}
