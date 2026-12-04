use crate::humanoid::HumanBone;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Requirement {
    #[error("an animation")]
    Animation,

    #[error("avatar data: a humanoid, meta and expressions")]
    Avatar,

    #[error("a humanoid with every required bone, missing {}", names(missing))]
    Humanoid { missing: Vec<HumanBone> },

    #[error("at least one node")]
    Skeleton,

    #[error("at least one vertex")]
    Vertices,

    #[error("finite vertex positions, mesh \"{0}\" has others")]
    FiniteVertices(String),

    #[error("at most {allowed} triangles, the model has {actual}")]
    Triangles { actual: u64, allowed: u64 },
}

fn names(bones: &[HumanBone]) -> String {
    bones
        .iter()
        .map(|bone| bone.name())
        .collect::<Vec<_>>()
        .join(", ")
}
