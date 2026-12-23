use rikka_model_core::glam::{Vec2, Vec4};
use rikka_model_core::{Filter, HumanBone, Sampler, Wrap};

use crate::component::{UnityMaterialValues, UnityTexture};
use crate::human::human_bone;
use crate::yaml::{self, Value};

const MATERIAL_TYPE: &str = "UnityEngine:Material";
const UNITY_WRAP_CLAMP: i64 = 1;
const UNITY_WRAP_MIRROR: i64 = 2;
const UNITY_FILTER_POINT: i64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Guid(u128);

impl Guid {
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.len() != 32 {
            return None;
        }
        u128::from_str_radix(text, 16)
            .ok()
            .filter(|value| *value != 0)
            .map(Self)
    }
}

impl std::fmt::Display for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub(crate) file_id: i64,
    pub(crate) guid: Guid,
}

impl Reference {
    pub(crate) fn read(value: &Value) -> Option<Self> {
        let file_id = value.get("fileID")?.integer()?;
        let guid = Guid::parse(value.get("guid")?.text()?)?;
        (file_id != 0).then_some(Self { file_id, guid })
    }
}

pub(crate) fn local_id(value: &Value) -> Option<i64> {
    value
        .get("fileID")?
        .integer()
        .filter(|file_id| *file_id != 0)
}

pub(crate) fn meta_guid(meta: &str) -> Option<Guid> {
    meta.lines()
        .find_map(|line| line.strip_prefix("guid:"))
        .and_then(|guid| Guid::parse(guid.trim()))
}

pub(crate) struct Meta(Value);

impl Meta {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        yaml::documents(text).into_iter().next().map(Self)
    }

    pub(crate) fn material_remaps(&self) -> Vec<(String, Guid)> {
        let Some(importer) = self.0.get("ModelImporter") else {
            return Vec::new();
        };
        let Some(remaps) = importer.get("externalObjects") else {
            return Vec::new();
        };
        remaps
            .items()
            .iter()
            .filter_map(|remap| {
                let first = remap.get("first")?;
                (first.get("type")?.text()? == MATERIAL_TYPE).then_some(())?;
                let name = first.get("name")?.text()?.to_owned();
                let material = Reference::read(remap.get("second")?)?;
                Some((name, material.guid))
            })
            .collect()
    }

    pub(crate) fn human_bones(&self) -> Vec<(HumanBone, &str)> {
        let Some(described) = self
            .0
            .get("ModelImporter")
            .and_then(|importer| importer.get("humanDescription"))
            .and_then(|description| description.get("human"))
        else {
            return Vec::new();
        };
        described
            .items()
            .iter()
            .filter_map(|entry| {
                let bone = human_bone(entry.get("humanName")?.text()?)?;
                Some((bone, entry.get("boneName")?.text()?))
            })
            .collect()
    }

    pub(crate) fn named_objects(&self) -> Vec<(i64, &str)> {
        let Some(importer) = self.0.get("ModelImporter") else {
            return Vec::new();
        };
        let recycled = importer
            .get("fileIDToRecycleName")
            .map(Value::entries)
            .unwrap_or_default()
            .iter()
            .filter_map(|(id, name)| Some((id.parse().ok()?, name.text()?)));
        let tabled = importer
            .get("internalIDToNameTable")
            .map(Value::items)
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| {
                let (_, id) = entry.get("first")?.entries().first()?;
                Some((id.integer()?, entry.get("second")?.text()?))
            });
        recycled.chain(tabled).collect()
    }

    pub(crate) fn sampler(&self) -> Sampler {
        let settings = self
            .0
            .get("TextureImporter")
            .and_then(|importer| importer.get("textureSettings"));
        let setting = |names: &[&str]| {
            names.iter().find_map(|name| {
                settings
                    .and_then(|settings| settings.get(name))
                    .and_then(Value::integer)
            })
        };
        let wrap = |names: &[&str]| match setting(names) {
            Some(UNITY_WRAP_CLAMP) => Wrap::Clamp,
            Some(UNITY_WRAP_MIRROR) => Wrap::Mirror,
            _ => Wrap::Repeat,
        };
        Sampler {
            filter: match setting(&["filterMode"]) {
                Some(UNITY_FILTER_POINT) => Filter::Nearest,
                _ => Filter::Linear,
            },
            wrap_u: wrap(&["wrapU", "wrapMode"]),
            wrap_v: wrap(&["wrapV", "wrapMode"]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TexEnv {
    pub(crate) texture: Guid,
    pub(crate) scale: Vec2,
    pub(crate) offset: Vec2,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UnityMaterial {
    pub(crate) shader: Option<Reference>,
    pub(crate) keywords: Vec<String>,
    pub(crate) queue: Option<i32>,
    textures: Vec<(String, TexEnv)>,
    floats: Vec<(String, f32)>,
    colors: Vec<(String, Vec4)>,
}

impl UnityMaterial {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let documents = yaml::documents(text);
        let material = documents
            .iter()
            .find_map(|document| document.get("Material"))?;
        let saved = material.get("m_SavedProperties");
        let properties = |name: &str| {
            saved
                .and_then(|saved| saved.get(name))
                .map(Value::items)
                .unwrap_or_default()
                .iter()
                .filter_map(property)
        };
        let mut keywords: Vec<String> = material
            .get("m_ValidKeywords")
            .map(Value::items)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::text)
            .map(str::to_owned)
            .collect();
        if let Some(listed) = material.get("m_ShaderKeywords").and_then(Value::text) {
            keywords.extend(listed.split_whitespace().map(str::to_owned));
        }
        Some(Self {
            shader: material.get("m_Shader").and_then(Reference::read),
            keywords,
            queue: material
                .get("m_CustomRenderQueue")
                .and_then(Value::integer)
                .filter(|queue| *queue >= 0)
                .and_then(|queue| i32::try_from(queue).ok()),
            textures: properties("m_TexEnvs")
                .filter_map(|(name, value)| Some((name.to_owned(), tex_env(value)?)))
                .collect(),
            floats: properties("m_Floats")
                .filter_map(|(name, value)| Some((name.to_owned(), value.number()?)))
                .collect(),
            colors: properties("m_Colors")
                .filter_map(|(name, value)| Some((name.to_owned(), color(value)?)))
                .collect(),
        })
    }

    pub(crate) fn textures(&self) -> impl Iterator<Item = (&str, &TexEnv)> {
        self.textures
            .iter()
            .map(|(name, held)| (name.as_str(), held))
    }

    pub(crate) fn values(&self, textures: Vec<UnityTexture>) -> UnityMaterialValues {
        UnityMaterialValues {
            shader: self
                .shader
                .map(|shader| shader.guid.to_string())
                .unwrap_or_default(),
            queue: self.queue,
            keywords: self.keywords.clone(),
            numbers: self.floats.clone(),
            colors: self.colors.clone(),
            textures,
        }
    }

    pub(crate) fn float(&self, name: &str) -> Option<f32> {
        find(&self.floats, name).copied()
    }

    pub(crate) fn is_on(&self, name: &str) -> bool {
        self.float(name).is_some_and(|value| value >= 0.5)
    }

    pub(crate) fn color(&self, name: &str) -> Option<Vec4> {
        find(&self.colors, name).copied()
    }

    pub(crate) fn texture(&self, name: &str) -> Option<TexEnv> {
        find(&self.textures, name).copied()
    }

    pub(crate) fn has_keyword(&self, keyword: &str) -> bool {
        self.keywords.iter().any(|known| known == keyword)
    }
}

fn find<'a, T>(entries: &'a [(String, T)], name: &str) -> Option<&'a T> {
    entries
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value)
}

fn property(item: &Value) -> Option<(&str, &Value)> {
    if let (Some(first), Some(second)) = (item.get("first"), item.get("second")) {
        return Some((first.get("name")?.text()?, second));
    }
    match item.entries() {
        [(name, value)] => Some((name, value)),
        _ => None,
    }
}

fn tex_env(value: &Value) -> Option<TexEnv> {
    let texture = Reference::read(value.get("m_Texture")?)?;
    let pair = |name: &str, fallback: Vec2| {
        value
            .get(name)
            .and_then(|pair| {
                Some(Vec2::new(
                    pair.get("x")?.number()?,
                    pair.get("y")?.number()?,
                ))
            })
            .unwrap_or(fallback)
    };
    Some(TexEnv {
        texture: texture.guid,
        scale: pair("m_Scale", Vec2::ONE),
        offset: pair("m_Offset", Vec2::ZERO),
    })
}

fn color(value: &Value) -> Option<Vec4> {
    let channel = |name: &str| value.get(name).and_then(Value::number);
    Some(Vec4::new(
        channel("r")?,
        channel("g")?,
        channel("b")?,
        channel("a").unwrap_or(1.0),
    ))
}
