use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Write;

use rikka_deflate::{Deflater, Level};
use rikka_file_format::JsonFormat;
use rikka_strict_zip::{Packed, Writer};
use serde::Serialize;

use super::files::{ConstructionFile, ImageHeader, MaterialsFile, ModelFile, PartFile};
use super::shared::{self, Shelf};
use super::{MEDIA_TYPE, layout};
use crate::PARALLEL;
use crate::digest::Digest;
use crate::document::{Document, Materials, Part};
use crate::error::{Error, Result};
use crate::json;
use crate::mesh::StoredArray;
use crate::reference::PartRef;

pub(super) const FORMAT: JsonFormat = JsonFormat::new("rikka-model3d");
const LEVEL: Level = Level::Balanced;

enum Content<'a> {
    Json(Vec<u8>),
    Array(&'a dyn StoredArray),
    Image(&'a [u8]),
}

impl Content<'_> {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Json(bytes) => bytes,
            Self::Array(array) => array.bytes(),
            Self::Image(bytes) => bytes,
        }
    }

    fn digest(&self) -> Digest {
        match self {
            Self::Json(bytes) => Digest::from_bytes(bytes),
            Self::Array(array) => array.digest(),
            Self::Image(bytes) => Digest::from_bytes(bytes),
        }
    }

    fn packed(&self) -> Packed<'_> {
        match self {
            Self::Image(bytes) => Packed::stored(bytes),
            Self::Json(_) | Self::Array(_) => {
                Packed::deflated(self.bytes(), &mut Deflater::new(LEVEL))
            }
        }
    }
}

struct Entry<'a> {
    path: String,
    content: Content<'a>,
}

pub(crate) struct Encoded<'a> {
    model: Vec<u8>,
    digests: BTreeMap<String, Digest>,
    entries: Vec<Entry<'a>>,
}

impl<'a> Encoded<'a> {
    pub(crate) fn new(document: &'a Document) -> Result<Encoded<'a>> {
        let mut collector = Collector::default();
        collector.document(document)?;
        let mut entries = collector.entries;
        entries.sort_by(|one, other| one.path.cmp(&other.path));
        let hashed = PARALLEL
            .grain(1)
            .map(&entries, |entry| entry.content.digest());
        let digests: BTreeMap<String, Digest> = entries
            .iter()
            .map(|entry| entry.path.clone())
            .zip(hashed)
            .collect();
        let model = json::encode(&FORMAT.envelope(&ModelFile {
            model: document.info.clone(),
            entries: digests.clone(),
        }))
        .map_err(|source| refused(layout::MODEL, source))?;
        Ok(Encoded {
            model,
            digests,
            entries,
        })
    }

    pub(crate) fn fingerprint(&self) -> Digest {
        Digest::from_bytes(&self.model)
    }

    pub(crate) fn into_pieces(mut self) -> BTreeMap<String, (Digest, Cow<'a, [u8]>)> {
        let model = (self.fingerprint(), Cow::Owned(self.model));
        let mut pieces = BTreeMap::from([(layout::MODEL.to_owned(), model)]);
        for entry in self.entries {
            let digest = match self.digests.remove(&entry.path) {
                Some(digest) => digest,
                None => entry.content.digest(),
            };
            let bytes = match entry.content {
                Content::Json(bytes) => Cow::Owned(bytes),
                Content::Array(array) => Cow::Borrowed(array.bytes()),
                Content::Image(bytes) => Cow::Borrowed(bytes),
            };
            pieces.insert(entry.path, (digest, bytes));
        }
        pieces
    }

    pub(crate) fn write<W: Write>(&self, out: W) -> Result<W> {
        let mut writer = Writer::new(out, MEDIA_TYPE)?;
        let mut deflater = Deflater::new(LEVEL);
        writer.add(layout::MODEL, &Packed::deflated(&self.model, &mut deflater))?;
        for batch in self.entries.chunks(BATCH) {
            let packed = PARALLEL.grain(1).map(batch, |entry| entry.content.packed());
            for (entry, packed) in batch.iter().zip(&packed) {
                writer.add(&entry.path, packed)?;
            }
        }
        Ok(writer.finish()?)
    }
}

const BATCH: usize = 256;

fn refused(entry: &str, source: serde_json::Error) -> Error {
    Error::Json {
        entry: entry.to_owned(),
        source: source.into(),
    }
}

#[derive(Default)]
struct Collector<'a> {
    entries: Vec<Entry<'a>>,
}

impl Shelf for Collector<'_> {
    type Error = Error;

    fn put(&mut self, path: String, file: &impl Serialize) -> Result<()> {
        let bytes = json::encode(file).map_err(|source| refused(&path, source))?;
        self.entries.push(Entry {
            path,
            content: Content::Json(bytes),
        });
        Ok(())
    }
}

impl<'a> Collector<'a> {
    fn document(&mut self, document: &'a Document) -> Result<()> {
        shared::put_all(document, self)?;
        for owner in document.owners() {
            let images = document
                .materials_of(&owner)
                .into_iter()
                .flat_map(|materials| &materials.images);
            for (key, image) in images {
                self.entries.push(Entry {
                    path: layout::image(&owner, key, image.format),
                    content: Content::Image(&image.bytes),
                });
            }
        }
        for (part, held) in document.parts() {
            self.part(&part, held)?;
        }
        Ok(())
    }

    fn part(&mut self, part: &PartRef, held: &'a Part) -> Result<()> {
        self.put(layout::part(part), &PartFile::from_part(held))?;
        for (place, mesh) in held.meshes() {
            for (name, array) in mesh.arrays() {
                self.entries.push(Entry {
                    path: layout::array(part, &place, &name),
                    content: Content::Array(array),
                });
            }
        }
        Ok(())
    }
}

impl MaterialsFile {
    pub(crate) fn from_materials(materials: &Materials) -> MaterialsFile {
        MaterialsFile {
            images: materials
                .images
                .iter()
                .map(|(key, image)| {
                    let header = ImageHeader {
                        name: image.name.clone(),
                        format: image.format,
                    };
                    (key.clone(), header)
                })
                .collect(),
            materials: materials.materials.clone(),
        }
    }
}

impl PartFile {
    pub(crate) fn from_part(part: &Part) -> PartFile {
        PartFile {
            part: part.definition.clone(),
            mesh: part.mesh.header(),
            construction: part.construction.as_ref().map(|held| ConstructionFile {
                cage: held.cage.header(),
                modifiers: held.modifiers.clone(),
                built: held.built,
            }),
            levels: part
                .levels
                .iter()
                .map(|(level, mesh)| (level.clone(), mesh.header()))
                .collect(),
        }
    }

    pub(crate) fn without_counts(self) -> PartFile {
        PartFile {
            part: self.part,
            mesh: self.mesh.without_counts(),
            construction: self.construction.map(|held| ConstructionFile {
                cage: held.cage.without_counts(),
                ..held
            }),
            levels: self
                .levels
                .into_iter()
                .map(|(level, header)| (level, header.without_counts()))
                .collect(),
        }
    }
}
