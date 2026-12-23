use crate::hash::xxh64;

const ROOT: &str = "//RootNode/root";

/// The objects Unity makes for a node of a model file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelObject {
    GameObject,
    Transform,
    SkinnedMeshRenderer,
    MeshRenderer,
    /// Only the root of a model has one.
    Animator,
}

impl ModelObject {
    /// The name Unity writes above the fields of objects of this kind.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::GameObject => "GameObject",
            Self::Transform => "Transform",
            Self::SkinnedMeshRenderer => "SkinnedMeshRenderer",
            Self::MeshRenderer => "MeshRenderer",
            Self::Animator => "Animator",
        }
    }

    /// The class number Unity writes before objects of this kind.
    #[must_use]
    pub fn class(self) -> u32 {
        match self {
            Self::GameObject => 1,
            Self::Transform => 4,
            Self::MeshRenderer => 23,
            Self::Animator => 95,
            Self::SkinnedMeshRenderer => 137,
        }
    }

    /// The id the object has inside its file. The path holds the names of the node and those
    /// above it, each after a slash; the root of the model has an empty one.
    #[must_use]
    pub fn id(self, path: &str) -> i64 {
        let name = self.name();
        let object = match self {
            Self::GameObject => String::new(),
            _ => format!("/{name}"),
        };
        xxh64(format!("Type:{name}->{ROOT}{path}{object}0").as_bytes()) as i64
    }
}
