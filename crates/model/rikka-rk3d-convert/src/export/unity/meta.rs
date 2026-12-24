use std::fmt::Write;

use rikka_model_core::{HumanBone, Transform};
use rikka_rk3d::{Filtering, Wrapping};
use rikka_unity::{UnityGuid, UnityYaml, unity_bone_name};

const MATERIAL_ID: i64 = 2_100_000;
const SIDE_MINIMUM: u32 = 32;
const SIDE_MAXIMUM: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum TextureKind {
    Color,
    Data,
    Normal,
}

impl TextureKind {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Data => "data",
            Self::Normal => "normal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Sampling {
    pub(super) wrap_u: Wrapping,
    pub(super) wrap_v: Wrapping,
    pub(super) filter: Filtering,
}

fn start(guid: UnityGuid) -> String {
    format!("fileFormatVersion: 2\nguid: {guid}\n")
}

fn end(meta: &mut String) {
    meta.push_str("  userData: \n  assetBundleName: \n  assetBundleVariant: \n");
}

pub(super) fn prefab(guid: UnityGuid) -> String {
    let mut meta = start(guid);
    meta.push_str("PrefabImporter:\n  externalObjects: {}\n");
    end(&mut meta);
    meta
}

pub(super) fn material(guid: UnityGuid) -> String {
    let mut meta = start(guid);
    meta.push_str("NativeFormatImporter:\n  externalObjects: {}\n  mainObjectFileID: 2100000\n");
    end(&mut meta);
    meta
}

pub(super) fn texture(
    guid: UnityGuid,
    kind: TextureKind,
    sampling: Sampling,
    (width, height): (u32, u32),
) -> String {
    let side = width
        .max(height)
        .clamp(SIDE_MINIMUM, SIDE_MAXIMUM)
        .next_power_of_two();
    let wrap = |wrapping| match wrapping {
        Wrapping::Repeat => 0,
        Wrapping::Clamp => 1,
        Wrapping::Mirror => 2,
    };
    let is_color = i32::from(kind == TextureKind::Color);
    let mut meta = start(guid);
    let _ = write!(
        meta,
        "TextureImporter:
  internalIDToNameTable: []
  externalObjects: {{}}
  serializedVersion: 12
  mipmaps:
    mipMapMode: 0
    enableMipMap: 1
    sRGBTexture: {is_color}
    linearTexture: 0
  isReadable: 0
  streamingMipmaps: 1
  streamingMipmapsPriority: 0
  maxTextureSize: {side}
  textureSettings:
    serializedVersion: 2
    filterMode: {filter}
    aniso: 1
    mipBias: 0
    wrapU: {wrap_u}
    wrapV: {wrap_v}
    wrapW: 0
  alphaUsage: 1
  alphaIsTransparency: {is_color}
  textureType: {texture_type}
  textureShape: 1
  platformSettings:
  - serializedVersion: 3
    buildTarget: DefaultTexturePlatform
    maxTextureSize: {side}
    resizeAlgorithm: 0
    textureFormat: -1
    textureCompression: 1
    compressionQuality: 50
    crunchedCompression: 0
    allowsAlphaSplitting: 0
    overridden: 0
",
        filter = match sampling.filter {
            Filtering::Nearest => 0,
            Filtering::Linear => 1,
        },
        wrap_u = wrap(sampling.wrap_u),
        wrap_v = wrap(sampling.wrap_v),
        texture_type = i32::from(kind == TextureKind::Normal),
    );
    end(&mut meta);
    meta
}

pub(super) struct Resting<'a> {
    pub(super) name: &'a str,
    pub(super) parent: Option<&'a str>,
    pub(super) local: Transform,
}

pub(super) struct ModelMeta<'a> {
    pub(super) guid: UnityGuid,
    pub(super) stem: &'a str,
    pub(super) materials: Vec<(&'a str, UnityGuid)>,
    pub(super) human: Vec<(HumanBone, &'a str)>,
    pub(super) skeleton: Vec<Resting<'a>>,
    pub(super) has_morph_normals: bool,
}

pub(super) fn model(model: &ModelMeta<'_>) -> String {
    let mut meta = start(model.guid);
    meta.push_str(
        "ModelImporter:\n  serializedVersion: 22200\n  internalIDToNameTable: []\n  externalObjects:",
    );
    meta.push_str(if model.materials.is_empty() {
        " {}\n"
    } else {
        "\n"
    });
    for (name, material) in &model.materials {
        let _ = write!(
            meta,
            "  - first:
      type: UnityEngine:Material
      assembly: UnityEngine.CoreModule
      name: {}
    second: {}
",
            UnityYaml::from(*name),
            UnityYaml::native(MATERIAL_ID, *material),
        );
    }
    let _ = write!(
        meta,
        "  materials:
    materialImportMode: 2
    materialName: 1
    materialSearch: 1
    materialLocation: 1
  meshes:
    lODScreenPercentages: []
    globalScale: 1
    meshCompression: 0
    addColliders: 0
    useSRGBMaterialColor: 1
    sortHierarchyByName: 0
    importVisibility: 0
    importBlendShapes: 1
    importBlendShapeDeformPercent: 1
    importCameras: 0
    importLights: 0
    fileIdsGeneration: 2
    swapUVChannels: 0
    generateSecondaryUV: 0
    useFileUnits: 1
    keepQuads: 0
    weldVertices: 1
    bakeAxisConversion: 0
    preserveHierarchy: 0
    skinWeightsMode: 0
    maxBonesPerVertex: 4
    minBoneWeight: 0.001
    optimizeBones: 1
    meshOptimizationFlags: -1
    indexFormat: 0
    useFileScale: 1
  tangentSpace:
    normalSmoothAngle: 60
    normalImportMode: 0
    tangentImportMode: 3
    normalCalculationMode: 4
    legacyComputeAllNormalsFromSmoothingGroupsWhenMeshHasBlendShapes: 0
    blendShapeNormalImportMode: {morph_normals}
    normalSmoothingSource: 0
  isReadable: 1
  importAnimation: 1
  humanDescription:
    serializedVersion: 3
    human:",
        morph_normals = if model.has_morph_normals { 0 } else { 2 },
    );
    meta.push_str(if model.human.is_empty() {
        " []\n"
    } else {
        "\n"
    });
    for (bone, name) in &model.human {
        let _ = write!(
            meta,
            "    - boneName: {}
      humanName: {}
      limit:
        min: {{x: 0, y: 0, z: 0}}
        max: {{x: 0, y: 0, z: 0}}
        value: {{x: 0, y: 0, z: 0}}
        length: 0
        modified: 0
",
            UnityYaml::from(*name),
            unity_bone_name(*bone),
        );
    }
    let root = format!("{}(Clone)", model.stem);
    meta.push_str("    skeleton:\n");
    rest(&mut meta, &root, "", Transform::IDENTITY);
    for bone in &model.skeleton {
        rest(
            &mut meta,
            bone.name,
            bone.parent.unwrap_or(&root),
            bone.local,
        );
    }
    let _ = write!(
        meta,
        "    armTwist: 0.5
    foreArmTwist: 0.5
    upperLegTwist: 0.5
    legTwist: 0.5
    armStretch: 0.05
    legStretch: 0.05
    feetSpacing: 0
    globalScale: 1
    rootMotionBoneName: 
    hasTranslationDoF: 0
    hasExtraRoot: 1
    skeletonHasParents: 1
  lastHumanDescriptionAvatarSource: {{instanceID: 0}}
  autoGenerateAvatarMappingIfUnspecified: 1
  animationType: {kind}
  humanoidOversampling: 1
  avatarSetup: 1
  addHumanoidExtraRootOnlyWhenUsingAvatar: 1
  additionalBone: 0
",
        kind = if model.human.is_empty() { 2 } else { 3 },
    );
    end(&mut meta);
    meta
}

fn rest(meta: &mut String, name: &str, parent: &str, local: Transform) {
    let _ = write!(
        meta,
        "    - name: {}
      parentName: {}
      position: {}
      rotation: {}
      scale: {}
",
        UnityYaml::from(name),
        UnityYaml::from(parent),
        UnityYaml::from(local.translation),
        UnityYaml::from(local.rotation),
        UnityYaml::from(local.scale),
    );
}
