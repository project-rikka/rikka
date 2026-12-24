use std::collections::{BTreeMap, BTreeSet};

use rikka_model_core::Warning;
use rikka_rk3d::{Document, ElementRef, Hasher};
use rikka_unity::{UnityAsset, UnityGuid};
use rustc_hash::{FxHashMap, FxHashSet};

use super::UnityNeed;
use super::meta::{Sampling, TextureKind};

const FORBIDDEN: &str = "/\\<>:\"|?*#%&{}$!'@+`=";

#[derive(Default)]
pub(super) struct Names(FxHashSet<String>);

impl Names {
    pub(super) fn unique(&mut self, wanted: &str, fallback: &str) -> String {
        let cleaned = clean(wanted);
        let base = match cleaned.is_empty() {
            true => fallback,
            false => &cleaned,
        };
        let mut name = base.to_owned();
        let mut round = 1;
        while !self.0.insert(name.to_lowercase()) {
            round += 1;
            name = format!("{base}_{round}");
        }
        name
    }
}

pub(super) fn clean(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(
            |found| match found.is_control() || FORBIDDEN.contains(found) {
                true => '_',
                false => found,
            },
        )
        .collect();
    replaced.trim_matches([' ', '.']).to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Arrangement {
    Kept,
    Gloss { metallic: u32, roughness: u32 },
    Occlusion,
}

impl Arrangement {
    pub(super) fn gloss(metallic: f32, roughness: f32) -> Arrangement {
        Arrangement::Gloss {
            metallic: metallic.to_bits(),
            roughness: roughness.to_bits(),
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Kept => "",
            Self::Gloss { .. } => "gloss",
            Self::Occlusion => "occlusion",
        }
    }

    pub(super) fn arranged(self, pixel: [u8; 4]) -> [u8; 4] {
        let [red, green, blue, _] = pixel;
        let scaled =
            |channel: u8, factor: u32| (f32::from(channel) * f32::from_bits(factor)).round() as u8;
        match self {
            Self::Kept => pixel,
            Self::Gloss {
                metallic,
                roughness,
            } => {
                let metal = scaled(blue, metallic);
                [metal, metal, metal, 255 - scaled(green, roughness)]
            }
            Self::Occlusion => [red, red, red, 255],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct TextureOrigin {
    pub(super) image: ElementRef,
    pub(super) kind: TextureKind,
    pub(super) arrangement: Arrangement,
    pub(super) sampling: Sampling,
}

impl TextureOrigin {
    pub(super) fn is_variant_of(&self, other: &TextureOrigin) -> bool {
        self.image == other.image
            && self.kind == other.kind
            && self.arrangement.name() == other.arrangement.name()
    }
}

pub(super) struct Assets<'d> {
    pub(super) document: &'d Document,
    pub(super) folder: String,
    pub(super) made: Vec<UnityAsset>,
    pub(super) needs: BTreeSet<UnityNeed>,
    pub(super) warnings: Vec<Warning>,
    pub(super) files: Names,
    pub(super) materials: BTreeMap<ElementRef, (String, UnityGuid)>,
    pub(super) textures: FxHashMap<TextureOrigin, Option<UnityGuid>>,
}

impl<'d> Assets<'d> {
    pub(super) fn new(document: &'d Document) -> Assets<'d> {
        let name = clean(&document.info.name);
        Assets {
            document,
            folder: match name.is_empty() {
                true => "Model".to_owned(),
                false => name,
            },
            made: Vec::new(),
            needs: BTreeSet::new(),
            warnings: Vec::new(),
            files: Names::default(),
            materials: BTreeMap::new(),
            textures: FxHashMap::default(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.made.is_empty()
    }

    pub(super) fn seed(&self, kind: &str, what: &str) -> Hasher {
        Hasher::new()
            .field(b"unity")
            .field(&self.document.info.id.0)
            .field(kind.as_bytes())
            .field(what.as_bytes())
    }

    pub(super) fn guid(&self, kind: &str, what: &str) -> UnityGuid {
        let digest = self.seed(kind, what).finish();
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&digest.0[..16]);
        UnityGuid::new(u128::from_be_bytes(bytes))
    }

    pub(super) fn add(
        &mut self,
        guid: UnityGuid,
        file: &str,
        meta: String,
        bytes: impl Into<Vec<u8>>,
    ) {
        self.made.push(UnityAsset {
            guid,
            path: format!("Assets/{}/{file}", self.folder),
            meta,
            bytes: bytes.into(),
        });
    }

    pub(super) fn lose(&mut self, what: impl Into<String>) {
        self.warnings.push(Warning::Unsupported(what.into()));
    }

    pub(super) fn adapt(&mut self, what: impl Into<String>) {
        self.warnings.push(Warning::Repaired(what.into()));
    }
}
