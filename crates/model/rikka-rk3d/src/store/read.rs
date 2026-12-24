use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use rikka_strict_zip::{Archive, Entry, Limits, Method, Source};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::encode::FORMAT;
use super::files::{MaterialsFile, ModelFile, PartFile};
use super::layout::{self, Place};
use super::shared::{self, Supply};
use super::{Loaded, MEDIA_TYPE};
use crate::PARALLEL;
use crate::array::{Array, Element};
use crate::digest::Digest;
use crate::document::{Document, Image, Materials, MeshPlace, ModelInfo, Part};
use crate::error::{Error, Result};
use crate::json;
use crate::key::Key;
use crate::mesh::{ArrayReader, Mesh};
use crate::reference::{ElementRef, Owner, PartRef, Scope};

const VERIFIED_AT_ONCE: usize = 256;
const MAX_JSON_BYTES: u64 = 64 * 1024 * 1024;

/// An open file whose container and documents were checked. Numbers and images are read on
/// demand.
#[derive(Debug)]
pub struct Reader<S = File> {
    archive: Archive<S>,
    entries: BTreeMap<String, Digest>,
    fingerprint: Digest,
    outline: Outline,
}

#[derive(Debug)]
struct Outline {
    document: Document,
    materials: BTreeMap<Owner, MaterialsFile>,
    parts: BTreeMap<PartRef, PartFile>,
}

/// A document that holds only what one outfit wears and what that requires. It can be shown and
/// exported, not saved.
#[derive(Clone, Debug)]
pub struct PartialDocument(Document);

impl PartialDocument {
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.0
    }
}

impl Reader<File> {
    pub fn open(path: impl AsRef<Path>) -> Result<Reader<File>> {
        let path = path.as_ref();
        let file = File::open(path).map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Reader::from_source(file)
    }
}

impl<S: Source> Reader<S> {
    pub fn from_source(source: S) -> Result<Reader<S>> {
        let archive = Archive::open(source, MEDIA_TYPE, &Limits::FORMAT)?;
        let model = read_entry(&archive, layout::MODEL, archive.entry(layout::MODEL))?;
        let fingerprint = Digest::from_bytes(&model);
        let file: ModelFile = FORMAT.decode(&model)?;
        let expected = json::encode(&FORMAT.envelope(&file))
            .map_err(json::JsonError::from)
            .and_then(|expected| json::require_canonical(&model, &expected));
        expected.map_err(|source| Error::Json {
            entry: layout::MODEL.to_owned(),
            source,
        })?;
        check_listing(&archive, &file.entries)?;
        let mut documents = Documents::read(&archive, &file.entries)?;
        let outline = documents.outline(file.model)?;
        documents.finish()?;
        Ok(Reader {
            archive,
            entries: file.entries,
            fingerprint,
            outline,
        })
    }

    #[must_use]
    pub fn fingerprint(&self) -> Digest {
        self.fingerprint
    }

    #[must_use]
    pub fn info(&self) -> &ModelInfo {
        &self.outline.document.info
    }

    /// The names of the outfits by their keys.
    pub fn outfits(&self) -> impl Iterator<Item = (&Key, &str)> {
        self.outline
            .document
            .outfits
            .iter()
            .map(|(key, outfit)| (key, outfit.definition.name.as_str()))
    }

    /// Reads and checks the whole document.
    pub fn read(&self) -> Result<Loaded> {
        let parts = self.outline.parts.keys().cloned().collect();
        let images = self.every_image();
        let mut contents = Contents::read(self, &parts, &images)?;
        let document = self.assemble(&mut contents, &parts, &images)?;
        if let Some(name) = self
            .entries
            .keys()
            .find(|name| !name.ends_with(layout::JSON) && !contents.used.contains(*name))
        {
            return Err(Error::entry(name, "belongs to nothing in the model"));
        }
        document.require_valid()?;
        Ok(Loaded {
            document,
            fingerprint: self.fingerprint,
        })
    }

    /// Reads only the parts one outfit wears or requires and the images it shows, or the bare
    /// body without one.
    pub fn read_outfit(&self, outfit: Option<&Key>) -> Result<PartialDocument> {
        let document = &self.outline.document;
        let mut skeleton = document.clone();
        for (part, file) in &self.outline.parts {
            let part_without_numbers = Part::new(file.part.clone(), Mesh::new(file.mesh.lineage()));
            skeleton.insert_part(part, Arc::new(part_without_numbers));
        }
        let resolved = skeleton.resolve(outfit)?;
        let parts = skeleton.with_requirements(resolved.parts.keys().cloned());
        let materials: BTreeSet<ElementRef> = resolved
            .parts
            .values()
            .flat_map(|worn| worn.materials.values().cloned())
            .collect();
        let images = self.images_of(&materials);
        let mut contents = Contents::read(self, &parts, &images)?;
        self.assemble(&mut contents, &parts, &images)
            .map(PartialDocument)
    }

    /// Compares every entry with its hash, without building the document.
    pub fn verify(&self) -> Result<Digest> {
        let names: Vec<&str> = self.entries.keys().map(String::as_str).collect();
        for batch in names.chunks(VERIFIED_AT_ONCE) {
            verified(&self.archive, &self.entries, batch)?;
        }
        Ok(self.fingerprint)
    }

    fn every_image(&self) -> BTreeSet<(Owner, Key)> {
        self.outline
            .materials
            .iter()
            .flat_map(|(owner, file)| file.images.keys().map(|key| (owner.clone(), key.clone())))
            .collect()
    }

    fn images_of(&self, materials: &BTreeSet<ElementRef>) -> BTreeSet<(Owner, Key)> {
        let thumbnail = self
            .outline
            .document
            .targets
            .vrm
            .as_ref()
            .and_then(|vrm| vrm.meta.thumbnail.clone());
        materials
            .iter()
            .filter_map(|material| {
                let Scope::Owner(owner) = &material.scope else {
                    return None;
                };
                let file = self.outline.materials.get(owner)?;
                Some((owner, file.materials.get(&material.key)?))
            })
            .flat_map(|(owner, material)| {
                material
                    .images()
                    .into_iter()
                    .map(|image| image.resolved(&Scope::Owner(owner.clone())))
                    .collect::<Vec<_>>()
            })
            .chain(thumbnail)
            .filter_map(|image| match image.scope {
                Scope::Owner(owner) => Some((owner, image.key)),
                Scope::Local | Scope::Part(_) => None,
            })
            .collect()
    }

    fn assemble(
        &self,
        contents: &mut Contents,
        parts: &BTreeSet<PartRef>,
        images: &BTreeSet<(Owner, Key)>,
    ) -> Result<Document> {
        let mut document = self.outline.document.clone();
        for (owner, file) in &self.outline.materials {
            let mut materials = Materials {
                images: BTreeMap::new(),
                materials: file.materials.clone(),
            };
            for (key, header) in &file.images {
                if !images.contains(&(owner.clone(), key.clone())) {
                    continue;
                }
                let path = layout::image(owner, key, header.format);
                let (bytes, _) = contents.take(&path)?;
                materials.images.insert(
                    key.clone(),
                    Image {
                        name: header.name.clone(),
                        format: header.format,
                        bytes: bytes.into(),
                    },
                );
            }
            if let Some(held) = document.materials_mut(owner) {
                *held = materials;
            }
        }
        for part in parts {
            let file = &self.outline.parts[part];
            let mut arrays = MeshContents {
                contents: &mut *contents,
                part,
                mesh: MeshPlace::Shown,
            };
            let mesh = file.mesh.clone().read(&mut arrays)?;
            let construction = match file.construction.clone() {
                Some(construction) => {
                    arrays.mesh = MeshPlace::Cage;
                    let cage = construction.cage.clone().read(&mut arrays)?;
                    Some(construction.with_cage(cage))
                }
                None => None,
            };
            let levels = file
                .levels
                .iter()
                .map(|(level, header)| {
                    arrays.mesh = MeshPlace::Level(level.clone());
                    Ok((level.clone(), header.clone().read(&mut arrays)?))
                })
                .collect::<Result<_>>()?;
            let read = Part {
                definition: file.part.clone(),
                mesh,
                construction,
                levels,
            };
            document.insert_part(part, Arc::new(read));
        }
        Ok(document)
    }
}

fn read_entry<S: Source>(
    archive: &Archive<S>,
    name: &str,
    entry: Option<&Entry>,
) -> Result<Vec<u8>> {
    let entry = entry.ok_or_else(|| Error::entry(name, "is missing"))?;
    if name.ends_with(layout::JSON) && entry.len() > MAX_JSON_BYTES {
        return Err(Error::entry(name, "is larger than a document may be"));
    }
    Ok(archive.read(entry)?)
}

fn check_listing<S>(archive: &Archive<S>, entries: &BTreeMap<String, Digest>) -> Result<()>
where
    S: Source,
{
    let held = archive.entries();
    if held.get(1).map(Entry::name) != Some(layout::MODEL) {
        return Err(Error::entry(layout::MODEL, "is not the second entry"));
    }
    let mut listed = entries.keys();
    for entry in &held[2..] {
        let name = entry.name();
        if listed.next().map(String::as_str) != Some(name) {
            return Err(Error::entry(name, "is not where model.json lists it"));
        }
        let expected = match layout::is_deflated(name) {
            true => Method::Deflated,
            false => Method::Stored,
        };
        if entry.method() != expected {
            return Err(Error::entry(name, "is not compressed as it should be"));
        }
    }
    match listed.next() {
        Some(name) => Err(Error::entry(name, "is missing")),
        None => Ok(()),
    }
}

fn verified<S: Source>(
    archive: &Archive<S>,
    entries: &BTreeMap<String, Digest>,
    names: &[&str],
) -> Result<Vec<(Vec<u8>, Digest)>> {
    PARALLEL
        .grain(1)
        .map(names, |name| {
            let bytes = read_entry(archive, name, archive.entry(name))?;
            let digest = Digest::from_bytes(&bytes);
            match entries.get(*name) == Some(&digest) {
                true => Ok((bytes, digest)),
                false => Err(Error::entry(name, "differs from its hash in model.json")),
            }
        })
        .into_iter()
        .collect()
}

struct Documents {
    bytes: BTreeMap<String, Vec<u8>>,
}

impl Documents {
    fn read<S: Source>(
        archive: &Archive<S>,
        entries: &BTreeMap<String, Digest>,
    ) -> Result<Documents> {
        let names: Vec<&str> = entries
            .keys()
            .map(String::as_str)
            .filter(|name| name.ends_with(layout::JSON))
            .collect();
        let bytes = verified(archive, entries, &names)?;
        Ok(Documents {
            bytes: names
                .into_iter()
                .map(str::to_owned)
                .zip(bytes.into_iter().map(|(bytes, _)| bytes))
                .collect(),
        })
    }

    fn outline(&mut self, info: ModelInfo) -> Result<Outline> {
        let document = shared::take_all(info, self)?;
        let mut parts = BTreeMap::new();
        for path in self.paths() {
            if let Some(Place::Part(part)) = layout::place(&path)
                && let Some(file) = self.take::<PartFile>(&path)?
            {
                parts.insert(part, file);
            }
        }
        if let Some(part) = parts
            .keys()
            .find(|part: &&PartRef| document.parts_of(&part.owner).is_none())
        {
            return Err(Error::entry(&layout::part(part), "belongs to no outfit"));
        }
        let mut materials = BTreeMap::new();
        for owner in document.owners() {
            if let Some(file) = self.take(&layout::materials(&owner))? {
                materials.insert(owner, file);
            }
        }
        Ok(Outline {
            document,
            materials,
            parts,
        })
    }

    fn finish(self) -> Result<()> {
        match self.bytes.keys().next() {
            Some(name) => Err(Error::entry(name, "is not a document of the model")),
            None => Ok(()),
        }
    }
}

impl Supply for Documents {
    type Error = Error;

    fn paths(&self) -> Vec<String> {
        self.bytes.keys().cloned().collect()
    }

    fn take<T: DeserializeOwned + Serialize>(&mut self, path: &str) -> Result<Option<T>> {
        let Some(bytes) = self.bytes.remove(path) else {
            return Ok(None);
        };
        json::decode(&bytes)
            .map(Some)
            .map_err(|source| Error::Json {
                entry: path.to_owned(),
                source,
            })
    }

    fn needed<T: DeserializeOwned + Serialize + Default>(&mut self, path: &str) -> Result<T> {
        self.take(path)?
            .ok_or_else(|| Error::entry(path, "is missing"))
    }
}

struct Contents {
    entries: FxHashMap<String, (Vec<u8>, Digest)>,
    used: FxHashSet<String>,
}

impl Contents {
    fn read<S: Source>(
        reader: &Reader<S>,
        parts: &BTreeSet<PartRef>,
        images: &BTreeSet<(Owner, Key)>,
    ) -> Result<Contents> {
        let folders: Vec<String> = parts.iter().map(layout::part).collect();
        let mut names: Vec<String> = folders
            .iter()
            .filter_map(|document| document.strip_suffix("part.json"))
            .flat_map(|folder| {
                reader
                    .entries
                    .range(folder.to_owned()..)
                    .take_while(move |(name, _)| name.starts_with(folder))
                    .map(|(name, _)| name.clone())
            })
            .filter(|name| !name.ends_with(layout::JSON))
            .collect();
        for (owner, key) in images {
            if let Some(file) = reader.outline.materials.get(owner)
                && let Some(header) = file.images.get(key)
            {
                names.push(layout::image(owner, key, header.format));
            }
        }
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let bytes = verified(&reader.archive, &reader.entries, &borrowed)?;
        Ok(Contents {
            entries: names.into_iter().zip(bytes).collect(),
            used: FxHashSet::default(),
        })
    }

    fn take(&mut self, name: &str) -> Result<(Vec<u8>, Digest)> {
        let taken = self
            .entries
            .remove(name)
            .ok_or_else(|| Error::entry(name, "is missing"))?;
        self.used.insert(name.to_owned());
        Ok(taken)
    }
}

struct MeshContents<'a> {
    contents: &'a mut Contents,
    part: &'a PartRef,
    mesh: MeshPlace,
}

impl ArrayReader for MeshContents<'_> {
    type Error = Error;

    fn read<T: Element>(&mut self, name: &str, count: u32) -> Result<Array<T>> {
        if count == 0 {
            return Ok(Array::new());
        }
        let name = layout::array(self.part, &self.mesh, name);
        let (bytes, digest) = self.contents.take(&name)?;
        let expected = u64::from(count) * size_of::<T>() as u64;
        if bytes.len() as u64 != expected {
            let reason = format!("holds {} bytes, expected {expected}", bytes.len());
            return Err(Error::entry(&name, reason));
        }
        Array::from_bytes(&bytes, digest).ok_or_else(|| Error::entry(&name, "holds a broken value"))
    }

    fn mismatch(&self) -> Error {
        Error::entry(
            &layout::part(self.part),
            "names an array that has no values",
        )
    }
}
