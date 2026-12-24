use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::digest::Digest;
use crate::document::{
    Approval, Construction, Expression, ImageFormat, Material, ModelInfo, Modifier, PartDefinition,
    Pose,
};
use crate::key::Key;
use crate::mesh::{Mesh, MeshHeader};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelFile {
    pub(crate) model: ModelInfo,
    pub(crate) entries: BTreeMap<String, Digest>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PosesFile {
    pub(crate) poses: BTreeMap<Key, Pose>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApprovalsFile {
    pub(crate) approvals: Vec<Approval>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExpressionsFile {
    pub(crate) expressions: Vec<Expression>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaterialsFile {
    pub(crate) images: BTreeMap<Key, ImageHeader>,
    pub(crate) materials: BTreeMap<Key, Material>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImageHeader {
    pub(crate) name: String,
    pub(crate) format: ImageFormat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConstructionFile {
    pub(crate) cage: MeshHeader,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) modifiers: Vec<Modifier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) built: Option<Digest>,
}

impl ConstructionFile {
    pub(crate) fn with_cage(self, cage: Mesh) -> Construction {
        Construction {
            cage,
            modifiers: self.modifiers,
            built: self.built,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartFile {
    pub(crate) part: PartDefinition,
    pub(crate) mesh: MeshHeader,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) construction: Option<ConstructionFile>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) levels: BTreeMap<Key, MeshHeader>,
}

impl PartFile {
    /// Whether both describe the same meshes, whatever else differs.
    pub(crate) fn has_meshes_of(&self, other: &PartFile) -> bool {
        let cage = |file: &PartFile| file.construction.as_ref().map(|held| held.cage.clone());
        self.mesh == other.mesh && self.levels == other.levels && cage(self) == cage(other)
    }
}
