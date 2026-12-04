#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionFormat {
    Vmd,
    Gltf,
    Glb,
    Fbx,
    Vrma,
    Bvh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PieceKind {
    Figure { humanoid: bool, pmx: bool },
    Prop { humanoid: bool, pmx: bool },
    Camera,
    Look,
    Emitter,
    Wind,
    Sound,
    Scene,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Reason {
    #[error("BVH and VRM Animation hold only the motion of a skeleton")]
    SkeletonOnly,
    #[error("VRM Animation needs a humanoid skeleton")]
    NeedsHumanoid,
    #[error("VMD needs a PMX model or a humanoid figure")]
    NeedsMmdModel,
    #[error("VMD holds only MMD models, the camera and the leading light")]
    NotInVmd,
    #[error("sound tracks are kept only as Rikka motion")]
    SoundOnlyRikka,
}

impl Reason {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::SkeletonOnly => "skeleton_only",
            Self::NeedsHumanoid => "needs_humanoid",
            Self::NeedsMmdModel => "needs_mmd_model",
            Self::NotInVmd => "not_in_vmd",
            Self::SoundOnlyRikka => "sound_only_rikka",
        }
    }
}

impl MotionFormat {
    pub const ALL: [Self; 6] = [
        Self::Vmd,
        Self::Glb,
        Self::Gltf,
        Self::Fbx,
        Self::Vrma,
        Self::Bvh,
    ];

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Vmd => "vmd",
            Self::Gltf => "gltf",
            Self::Glb => "glb",
            Self::Fbx => "fbx",
            Self::Vrma => "vrma",
            Self::Bvh => "bvh",
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Vmd => "VMD",
            Self::Gltf => "glTF",
            Self::Glb => "GLB",
            Self::Fbx => "FBX",
            Self::Vrma => "VRM Animation",
            Self::Bvh => "BVH",
        }
    }

    pub const fn holds(self, kind: PieceKind) -> Result<(), Reason> {
        let skeletal = matches!(self, Self::Vrma | Self::Bvh);
        match kind {
            PieceKind::Sound => Err(Reason::SoundOnlyRikka),
            PieceKind::Figure { humanoid, pmx } => match self {
                Self::Vrma if !humanoid => Err(Reason::NeedsHumanoid),
                Self::Vmd if !humanoid && !pmx => Err(Reason::NeedsMmdModel),
                _ => Ok(()),
            },
            PieceKind::Prop { humanoid, pmx } => match self {
                Self::Vrma if !humanoid => Err(Reason::NeedsHumanoid),
                Self::Vmd if !pmx => Err(Reason::NeedsMmdModel),
                _ => Ok(()),
            },
            PieceKind::Camera | PieceKind::Look if skeletal => Err(Reason::SkeletonOnly),
            PieceKind::Camera | PieceKind::Look => Ok(()),
            PieceKind::Emitter | PieceKind::Wind | PieceKind::Scene => match self {
                Self::Vrma | Self::Bvh => Err(Reason::SkeletonOnly),
                Self::Vmd => Err(Reason::NotInVmd),
                Self::Gltf | Self::Glb | Self::Fbx => Ok(()),
            },
        }
    }

    #[must_use]
    pub const fn carries_meshes(self) -> bool {
        matches!(self, Self::Gltf | Self::Glb | Self::Fbx)
    }

    pub(crate) const fn is_gltf(self) -> bool {
        matches!(self, Self::Gltf | Self::Glb)
    }
}
