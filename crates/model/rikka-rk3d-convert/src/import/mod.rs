mod animation;
mod faces;
mod geometry;
mod material;
mod outfit;
mod parts;
mod pmx;
mod pose;
mod rig;
mod shared;
mod unity;
mod vrm;

use std::collections::BTreeMap;
use std::fs::File;
use std::sync::Arc;

use rikka_humanoid::Anatomy;
use rikka_mmd::Pmx;
use rikka_model_core::{
    HumanBone, ImageId, Import, ImportOptions, Limits, MaterialId, Model, ModelFile, NodeId,
    PartSlot, Progress, Registry, Warning,
};
use rikka_rk3d::{
    Digest, Document, ElementRef, Hasher, Key, KeyMaker, ModelId, ModelInfo, ModelKind, Outfit,
    OutfitDefinition, Owner, Part, PartRef, Source,
};
use rikka_types::CancelToken;
use rikka_vrm::Vrm;
use rustc_hash::FxHashMap;

use crate::error::{Error, Result};
use geometry::MorphPlace;
use rig::Bones;

pub use outfit::{Added, add_outfit};

const FIRST_OUTFIT: &str = "default";
const FIRST_OUTFIT_NAME: &str = "Default";

/// How a model becomes a document.
#[derive(Clone, Debug)]
#[must_use]
pub struct FromModel {
    name: String,
    kind: Option<ModelKind>,
    source: Option<(String, Digest)>,
    member: Option<String>,
    splits: bool,
}

impl FromModel {
    /// The name is for the outfit, and for the model when the model names itself nowhere.
    pub fn new(name: impl Into<String>) -> FromModel {
        FromModel {
            name: name.into(),
            kind: None,
            source: None,
            member: None,
            splits: true,
        }
    }

    /// Says what the model is instead of judging by its skeleton.
    pub fn kind(mut self, kind: ModelKind) -> FromModel {
        self.kind = Some(kind);
        self
    }

    /// Names the file the model was read from. Converting the same file again gives the same
    /// ids.
    pub fn source(mut self, name: impl Into<String>, sha256: Digest) -> FromModel {
        self.source = Some((name.into(), sha256));
        self
    }

    /// Tells the model from the others of the same file, which get other ids.
    pub fn member(mut self, member: impl Into<String>) -> FromModel {
        self.member = Some(member.into());
        self
    }

    /// Keeps every mesh whole instead of parting clothes, hair and body by their materials.
    pub fn whole_meshes(mut self) -> FromModel {
        self.splits = false;
        self
    }
}

/// A document made from a model, and what could not be kept.
#[derive(Clone, Debug)]
pub struct Converted {
    pub document: Document,
    pub warnings: Vec<Warning>,
}

/// Reads a model file with everything a document can keep.
#[derive(Debug)]
#[must_use]
pub struct FromFile {
    file: ModelFile,
    import: Import,
}

impl FromFile {
    pub fn new(file: &ModelFile, registry: Arc<Registry>) -> FromFile {
        let limits = Limits {
            max_file_bytes: u64::from(u32::MAX),
            max_resource_bytes: u64::from(u32::MAX),
            max_total_bytes: 2 * u64::from(u32::MAX),
            ..Limits::default()
        };
        let options = ImportOptions::new().detailed(true).limits(limits);
        FromFile {
            file: file.clone(),
            import: Import::file(file, registry).options(options),
        }
    }

    pub fn cancel(mut self, cancel: CancelToken) -> FromFile {
        self.import = self.import.cancel(cancel);
        self
    }

    pub fn progress(mut self, progress: impl Fn(Progress) + Send + Sync + 'static) -> FromFile {
        self.import = self.import.progress(progress);
        self
    }

    /// Makes a document as [`from_model`] does.
    pub fn convert(self) -> Result<Converted> {
        let name = self.file.stem();
        let (model, options) = self.read(&name)?;
        from_model(&model, &options)
    }

    /// Adds the clothes to a document as [`add_outfit`] does.
    pub fn add_outfit(self, document: &mut Document, name: &str) -> Result<Added> {
        let (model, options) = self.read(name)?;
        add_outfit(document, &model, &options)
    }

    fn read(self, name: &str) -> Result<(Model, FromModel)> {
        let FromFile { file, import } = self;
        let sha256 = File::open(file.path())
            .and_then(Digest::from_reader)
            .map_err(rikka_model_core::Error::from)?;
        let model = import.run()?;
        let options = FromModel::new(name).source(file.file_name(), sha256);
        let options = match file.member() {
            Some(member) => options.member(member),
            None => options,
        };
        Ok((model, options))
    }
}

/// Makes a document of one body from a model in metres with y up, as importers hand them out.
/// The clothes it recognizes become the first outfit.
pub fn from_model(model: &Model, options: &FromModel) -> Result<Converted> {
    let warnings = model.warnings.clone();
    if !model.meshes.iter().any(|mesh| !mesh.vertices.is_empty()) {
        return Err(Error::NoMesh);
    }
    let anatomy = Anatomy::recognize(model);
    let is_figure = anatomy.humanoid().bone(HumanBone::Hips).is_some()
        && anatomy.humanoid().bone(HumanBone::Head).is_some();
    let kind = options.kind.unwrap_or(match is_figure {
        true => ModelKind::Character,
        false => ModelKind::Prop,
    });
    let seed = match &options.source {
        Some((_, digest)) => Hasher::new().field(&digest.0),
        None => {
            let random = ModelId::random().map_err(rikka_rk3d::EditError::from)?;
            Hasher::new().field(&random.0)
        }
    };
    let seed = match &options.member {
        Some(member) => seed.field(member.as_bytes()),
        None => seed,
    };
    let mut info = ModelInfo::new(
        ModelId::derived(seed.clone()),
        kind,
        name_of(model).unwrap_or_else(|| options.name.clone()),
    );
    if let Some((name, sha256)) = &options.source {
        info.sources.push(Source::File {
            name: name.clone(),
            sha256: *sha256,
        });
    }
    let mut reading = Reading {
        model,
        seed,
        kind,
        splits: options.splits && kind == ModelKind::Character,
        bones: Bones::new(model, &anatomy),
        document: Document::new(info),
        parts: BTreeMap::new(),
        pulls: BTreeMap::new(),
        materials: FxHashMap::default(),
        morphs: FxHashMap::default(),
        nodes: FxHashMap::default(),
        images: FxHashMap::default(),
        expressions: KeyMaker::new(),
        warnings,
    };
    reading.run()?;
    let Reading {
        document,
        mut warnings,
        ..
    } = reading;
    let report = document.validate();
    if !report.is_empty() {
        return Err(rikka_rk3d::Error::Invalid(report).into());
    }
    warnings.dedup();
    Ok(Converted { document, warnings })
}

fn name_of(model: &Model) -> Option<String> {
    let vrm = model
        .extensions
        .get::<Vrm>()
        .map(|vrm| vrm.meta.name.trim());
    let pmx = model.extensions.get::<Pmx>().map(|pmx| pmx.name.trim());
    vrm.or(pmx)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

struct Reading<'m> {
    model: &'m Model,
    seed: Hasher,
    kind: ModelKind,
    splits: bool,
    bones: Bones,
    document: Document,
    parts: BTreeMap<PartRef, Part>,
    pulls: BTreeMap<PartRef, Vec<f32>>,
    materials: FxHashMap<MaterialId, ElementRef>,
    morphs: FxHashMap<(NodeId, u32), Vec<MorphPlace>>,
    nodes: FxHashMap<NodeId, Vec<PartRef>>,
    images: FxHashMap<ImageId, ElementRef>,
    expressions: KeyMaker,
    warnings: Vec<Warning>,
}

impl Reading<'_> {
    fn run(&mut self) -> Result<()> {
        for warning in std::mem::take(&mut self.bones.warnings) {
            self.warnings.push(Warning::Repaired(warning));
        }
        self.read_parts();
        if self.parts.is_empty() {
            return Err(Error::NoMesh);
        }
        self.read_materials();
        self.read_skeleton();
        self.read_vrm();
        self.read_pmx();
        self.read_unity();
        self.read_faces();
        self.read_animations();
        self.settle();
        self.read_poses();
        if !self.model.cameras.is_empty() || !self.model.lights.is_empty() {
            self.lose("cameras and lights are not kept");
        }
        Ok(())
    }

    fn lose(&mut self, what: impl Into<String>) {
        self.warnings.push(Warning::Unsupported(what.into()));
    }

    fn settle(&mut self) {
        let mut outfit = Outfit {
            definition: OutfitDefinition::new(FIRST_OUTFIT_NAME),
            ..Outfit::default()
        };
        let hidden: Vec<PartRef> = self
            .nodes
            .iter()
            .filter(|(node, _)| self.model.node(**node).hidden)
            .flat_map(|(_, parts)| parts.iter().cloned())
            .collect();
        for (place, part) in std::mem::take(&mut self.parts) {
            let is_worn = !hidden.contains(&place);
            let part_key = place.part.clone();
            match place.owner {
                Owner::Body => {
                    if is_worn {
                        self.document.body.definition.wear.insert(place);
                    }
                    self.document.body.parts.insert(part_key, Arc::new(part));
                }
                Owner::Outfit(_) => {
                    if is_worn {
                        outfit.definition.wear.insert(place);
                    }
                    outfit.parts.insert(part_key, Arc::new(part));
                }
            }
        }
        if !outfit.parts.is_empty() {
            let key = first_outfit();
            outfit.materials = self
                .document
                .outfits
                .remove(&key)
                .map(|held| held.materials)
                .unwrap_or_default();
            self.document.info.default_outfit = Some(key.clone());
            self.document.outfits.insert(key, outfit);
        } else {
            self.document.outfits.clear();
        }
    }

    fn main_part(&self) -> Option<PartRef> {
        self.parts
            .iter()
            .max_by_key(|(place, part)| {
                (
                    place.owner == Owner::Body,
                    part.definition.slot == PartSlot::Body,
                    part.mesh.point_count(),
                )
            })
            .map(|(place, _)| place.clone())
    }
}

fn first_outfit() -> Key {
    Key::new(FIRST_OUTFIT).expect("the name is a key")
}
