use std::collections::BTreeSet;
use std::path::PathBuf;

use modeler_edit::{SightFrom, Step, Where};
use rikka_rk3d::{Key, ModelKind, PartRef, TextureSlot};
use serde::{Deserialize, Deserializer};

/// One call, read and ready to be carried out.
#[derive(Debug)]
pub enum Order {
    Model(ModelOrder),
    Measure(Box<MeasureOrder>),
    View(Box<ViewOrder>),
    Check(CheckOrder),
    Edit(Box<Edit>),
    Reference(ReferenceOrder),
    History(HistoryOrder),
    New(NewOrder),
    Open(OpenOrder),
    Save(SaveOrder),
    Export(ExportOrder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Listing {
    Overview,
    Bones,
    Materials,
    Poses,
}

impl Listing {
    pub(crate) const NAMES: [&'static str; 4] = ["overview", "bones", "materials", "poses"];
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ModelOrder {
    pub part: Option<PartRef>,
    pub list: Option<Listing>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionsAt {
    /// 0 for x, 1 for y, 2 for z.
    #[serde(deserialize_with = "axis")]
    pub axis: usize,
    pub at: Option<Vec<f32>>,
    pub count: Option<usize>,
}

fn axis<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    let name = String::deserialize(deserializer)?;
    ["x", "y", "z"]
        .iter()
        .position(|axis| *axis == name)
        .ok_or_else(|| serde::de::Error::custom(format!("\"{name}\" is no axis; give x, y or z")))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasureOrder {
    pub part: PartRef,
    #[serde(rename = "where")]
    pub wanted: Option<Where>,
    pub sections: Option<SectionsAt>,
    #[serde(default)]
    pub points: bool,
    #[serde(default)]
    pub rims: bool,
    pub to: Option<PartRef>,
    pub pose: Option<Key>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModeName {
    #[default]
    Shaded,
    Clay,
    Wire,
    Parts,
    Facing,
    Checker,
    Weights,
}

impl ModeName {
    pub(crate) const NAMES: [&'static str; 7] = [
        "shaded", "clay", "wire", "parts", "facing", "checker", "weights",
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Ruling {
    Shown(bool),
    Every(f32),
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ViewOrder {
    #[serde(deserialize_with = "one_or_many")]
    pub from: Vec<SightFrom>,
    pub mode: ModeName,
    pub bone: Option<String>,
    pub parts: Option<BTreeSet<PartRef>>,
    pub outfit: Option<Key>,
    pub pose: Option<Key>,
    pub at: Option<[f32; 3]>,
    pub height: Option<f32>,
    pub grid: Option<Ruling>,
    pub reference: Option<Key>,
    pub opacity: Option<f32>,
    pub compare: bool,
    pub width: Option<u32>,
    pub uv: Option<String>,
    pub slot: Option<TextureSlot>,
}

fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<SightFrom>, D::Error> {
    let one = |value| serde_json::from_value(value).map_err(serde::de::Error::custom);
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(items) => items.into_iter().map(one).collect(),
        item => one(item).map(|sight| vec![sight]),
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CheckOrder {
    pub parts: Option<BTreeSet<PartRef>>,
    pub outfits: Option<BTreeSet<Key>>,
    pub poses: Option<BTreeSet<Key>>,
}

#[derive(Debug)]
pub struct Edit {
    pub name: String,
    pub steps: Vec<Step>,
    pub view: Option<ViewOrder>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnchorAt {
    pub pixel: [f32; 2],
    pub at: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceOrder {
    pub reference: Key,
    pub path: Option<PathBuf>,
    pub from: Option<SightFrom>,
    pub anchors: Option<[AnchorAt; 2]>,
    #[serde(default)]
    pub remove: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Travel {
    List,
    Undo,
    Redo,
    Revisit,
    Compare,
    TakeBack,
    Restore,
}

impl Travel {
    pub(crate) const NAMES: [&'static str; 7] = [
        "list",
        "undo",
        "redo",
        "revisit",
        "compare",
        "take-back",
        "restore",
    ];
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryOrder {
    pub action: Travel,
    pub steps: Option<usize>,
    pub index: Option<u32>,
    pub to: Option<u32>,
    pub part: Option<PartRef>,
}

/// What a new model starts with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Start {
    Female,
    Male,
    #[default]
    None,
}

impl Start {
    pub(crate) const NAMES: [&'static str; 3] = ["female", "male", "none"];
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewOrder {
    pub path: PathBuf,
    pub name: String,
    #[serde(default)]
    pub body: Start,
    pub kind: Option<ModelKind>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenOrder {
    pub path: PathBuf,
    pub outfit: Option<String>,
    #[serde(default)]
    pub discard: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SaveOrder {
    pub path: Option<PathBuf>,
    pub anyway: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportOrder {
    pub path: PathBuf,
    pub outfit: Option<Key>,
}
