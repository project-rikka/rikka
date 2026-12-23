use std::collections::BTreeMap;

use glam::{Quat, Vec3};
use rikka_model_core::{HumanBone, NodeId};
use rikka_rk3d::{
    ColliderUse, ElementRef, EyeLook, LipSync, LookRotations, Owner, PartRef, Role, Scope, Viseme,
    VrchatTarget,
};
use rikka_unity::{ModelObject, UnityYaml};

use super::assets::Assets;
use super::avatar::Avatar;
use super::prefab::{Holder, Prefab, Record};
use super::script::Script;
use crate::export::Built;
use crate::export::shapes::add_shape;
use crate::unity_axes::{point, rotation};

const EYES_ABOVE_HEAD: Vec3 = Vec3::new(0.0, 0.06, 0.08);
const VIEW_BEFORE_EYES: f32 = 0.02;
const VOWELS_NEEDED: usize = 3;

const FROM_VOWELS: [(Viseme, &[(Viseme, f32)]); 12] = [
    (Viseme::Sil, &[]),
    (Viseme::Pp, &[]),
    (Viseme::Ff, &[(Viseme::Ih, 0.3)]),
    (Viseme::Th, &[(Viseme::Aa, 0.2), (Viseme::Ih, 0.3)]),
    (Viseme::Dd, &[(Viseme::Aa, 0.3), (Viseme::Ih, 0.3)]),
    (Viseme::Kk, &[(Viseme::Aa, 0.4), (Viseme::Ih, 0.2)]),
    (Viseme::Ch, &[(Viseme::Ih, 0.6), (Viseme::Ou, 0.3)]),
    (Viseme::Ss, &[(Viseme::Ih, 0.6)]),
    (Viseme::Nn, &[(Viseme::Aa, 0.15), (Viseme::Ih, 0.4)]),
    (Viseme::Rr, &[(Viseme::Ih, 0.3), (Viseme::Oh, 0.3)]),
    (Viseme::E, &[(Viseme::Aa, 0.5), (Viseme::Ih, 0.3)]),
    (Viseme::Oh, &[(Viseme::Aa, 0.3), (Viseme::Ou, 0.6)]),
];

pub(super) struct Face {
    node: NodeId,
    morphs: BTreeMap<Viseme, u32>,
}

impl Face {
    pub(super) fn plan(assets: &mut Assets<'_>, built: &mut Built) -> Option<Face> {
        let mut spoken: BTreeMap<PartRef, BTreeMap<Viseme, u32>> = BTreeMap::new();
        for expression in &assets.document.body.expressions {
            let Some(shapes) = built.expressions.get(&expression.key) else {
                continue;
            };
            for role in &expression.roles {
                if let Role::Viseme { sound } = role {
                    for (part, morph) in shapes {
                        spoken
                            .entry(part.clone())
                            .or_default()
                            .entry(*sound)
                            .or_insert(*morph);
                    }
                }
            }
        }
        if spoken.len() > 1 {
            assets.lose("speech moves several parts of the model, and VRChat moves one of them");
        }
        let (part, mut morphs) = spoken.into_iter().max_by_key(|(_, morphs)| morphs.len())?;
        let node = built.parts.get(&part)?.node;
        let vowels = [Viseme::Aa, Viseme::Ih, Viseme::Ou, Viseme::E, Viseme::Oh];
        let known = vowels
            .iter()
            .filter(|vowel| morphs.contains_key(vowel))
            .count();
        if known >= VOWELS_NEEDED {
            let held = morphs.clone();
            for (sound, parts) in FROM_VOWELS {
                let binds: Vec<(u32, f32)> = parts
                    .iter()
                    .filter_map(|(vowel, share)| Some((*held.get(vowel)?, *share)))
                    .collect();
                if !held.contains_key(&sound)
                    && let Some(made) = add_shape(
                        &mut built.model,
                        node,
                        &format!("vrc.v_{}", spelled(sound)),
                        &binds,
                    )
                {
                    morphs.insert(sound, made);
                }
            }
            if morphs.len() > held.len() {
                assets.adapt("mouth shapes the model lacks were mixed from its vowels");
            }
        }
        Some(Face { node, morphs })
    }
}

fn spelled(sound: Viseme) -> &'static str {
    match sound {
        Viseme::Sil => "sil",
        Viseme::Pp => "pp",
        Viseme::Ff => "ff",
        Viseme::Th => "th",
        Viseme::Dd => "dd",
        Viseme::Kk => "kk",
        Viseme::Ch => "ch",
        Viseme::Ss => "ss",
        Viseme::Nn => "nn",
        Viseme::Rr => "rr",
        Viseme::Aa => "aa",
        Viseme::E => "e",
        Viseme::Ih => "ih",
        Viseme::Oh => "oh",
        Viseme::Ou => "ou",
    }
}

fn viewpoint(avatar: &Avatar) -> Vec3 {
    let worlds = avatar.built.model.world_transforms();
    let place = |bone| {
        let node = avatar.humanoid.bone(bone)?;
        Some(worlds[node.index()].w_axis.truncate())
    };
    let ahead = Vec3::Z * VIEW_BEFORE_EYES;
    match (place(HumanBone::LeftEye), place(HumanBone::RightEye)) {
        (Some(left), Some(right)) => (left + right) / 2.0 + ahead,
        _ => place(HumanBone::Head).unwrap_or(Vec3::Y) + EYES_ABOVE_HEAD + ahead,
    }
}

pub(super) fn describe(assets: &mut Assets<'_>, avatar: &Avatar, prefab: &mut Prefab) {
    let target = assets.document.targets.vrchat.as_ref();
    let has_visemes = avatar.face.is_some();
    let lift = Vec3::Y * avatar.built.resolved.floor_offset;
    let view = target.map_or_else(|| viewpoint(avatar), |target| target.viewpoint + lift);
    let lip_sync = match target {
        Some(target) => target.lip_sync,
        None if has_visemes => LipSync::Visemes,
        None => LipSync::None,
    };
    let mut fields = Record::default();
    fields
        .set("Name", "")
        .set("ViewPosition", point(view))
        .set("Animations", 0)
        .set("ScaleIPD", 1);
    speak(assets, avatar, prefab, lip_sync, &mut fields);
    fields
        .set("unityVersion", "")
        .set("customExpressions", 0)
        .set("expressionsMenu", UnityYaml::object(0))
        .set("expressionParameters", UnityYaml::object(0));
    let eyes = target.and_then(|target| target.eyes.as_ref());
    fields.set("enableEyeLook", eyes.is_some());
    if let Some(eyes) = eyes {
        let look = look(assets, avatar, prefab, eyes);
        fields.set("customEyeLookSettings", look.into_yaml());
    }
    fields.set("customizeAnimationLayers", 0);
    for (name, layers) in [
        ("baseAnimationLayers", [0, 4, 5]),
        ("specialAnimationLayers", [6, 7, 8]),
    ] {
        let layers = layers.map(|layer| {
            UnityYaml::fields([
                ("isEnabled", 0.into()),
                ("type", layer.into()),
                ("animatorController", UnityYaml::object(0)),
                ("mask", UnityYaml::object(0)),
                ("isDefault", 1.into()),
            ])
        });
        fields.set(name, UnityYaml::items(layers));
    }
    fields.set("autoFootsteps", 1).set("autoLocomotion", 1);
    if let Some(target) = target {
        colliders(avatar, prefab, target, &mut fields);
    }
    prefab.add_component(Holder::Model(""), Script::AvatarDescriptor, fields);
    let mut pipeline = Record::default();
    pipeline
        .set("launchedFromSDKPipeline", 0)
        .set("completedSDKPipeline", 0)
        .set("blueprintId", "")
        .set("contentType", 0)
        .set("assetBundleUnityVersion", "")
        .set("fallbackStatus", 0);
    prefab.add_component(Holder::Model(""), Script::PipelineManager, pipeline);
}

fn speak(
    assets: &mut Assets<'_>,
    avatar: &Avatar,
    prefab: &mut Prefab,
    lip_sync: LipSync,
    fields: &mut Record,
) {
    let face = avatar.face.as_ref();
    let jaw = avatar.humanoid.bone(HumanBone::Jaw);
    let open = face.and_then(|face| {
        let morph = face.morphs.get(&Viseme::Aa)?;
        avatar.morph_name(face.node, *morph)
    });
    let kind = match lip_sync {
        LipSync::JawBone if jaw.is_some() => 1,
        LipSync::JawMorph if open.is_some() => 2,
        LipSync::Visemes if face.is_some() => 3,
        LipSync::None => 0,
        _ => {
            assets.lose("the model lacks what its lip sync moves");
            0
        }
    };
    let jaw = jaw.filter(|_| kind == 1).map_or_else(
        || UnityYaml::object(0),
        |node| prefab.borrow(ModelObject::Transform, avatar.path(node)),
    );
    let mesh = match face.filter(|_| kind >= 2) {
        Some(face) => prefab.borrow(avatar.renderer(face.node), avatar.path(face.node)),
        None => UnityYaml::object(0),
    };
    let sounds = face.filter(|_| kind == 3).map(|face| {
        Viseme::ALL.map(|sound| {
            let name = face
                .morphs
                .get(&sound)
                .and_then(|morph| avatar.morph_name(face.node, *morph));
            UnityYaml::from(name.unwrap_or("-none-"))
        })
    });
    fields
        .set("lipSync", kind)
        .set("lipSyncJawBone", jaw)
        .set("VisemeSkinnedMesh", mesh)
        .set("MouthOpenBlendShapeName", open.unwrap_or(""))
        .set(
            "VisemeBlendShapes",
            UnityYaml::items(sounds.into_iter().flatten()),
        );
}

fn look(assets: &mut Assets<'_>, avatar: &Avatar, prefab: &mut Prefab, eyes: &EyeLook) -> Record {
    let mut eye = |bone| match avatar.humanoid.bone(bone) {
        Some(node) => prefab.borrow(ModelObject::Transform, avatar.path(node)),
        None => UnityYaml::object(0),
    };
    let mut movement = Record::default();
    movement
        .set("confidence", eyes.confidence)
        .set("excitement", eyes.excitement);
    let mut fields = Record::default();
    fields
        .set("eyeMovement", movement.into_yaml())
        .set("leftEye", eye(HumanBone::LeftEye))
        .set("rightEye", eye(HumanBone::RightEye));
    type Turn = fn(&LookRotations) -> Quat;
    let turns: [(&str, Turn); 5] = [
        ("eyesLookingStraight", |look| look.straight),
        ("eyesLookingUp", |look| look.up),
        ("eyesLookingDown", |look| look.down),
        ("eyesLookingLeft", |look| look.left),
        ("eyesLookingRight", |look| look.right),
    ];
    for (name, turn) in turns {
        let (left, right) = (turn(&eyes.left_eye), turn(&eyes.right_eye));
        let mut held = Record::default();
        held.set("linked", left == right)
            .set("left", rotation(left))
            .set("right", rotation(right));
        fields.set(name, held.into_yaml());
    }
    let lids = eyes.eyelids.as_ref().map(|lids| {
        [&lids.blink, &lids.looking_up, &lids.looking_down].map(|morph| {
            let place: ElementRef = morph.as_ref()?.resolved(&Scope::Owner(Owner::Body));
            let Scope::Part(part) = &place.scope else {
                return None;
            };
            let shown = avatar.built.parts.get(part)?;
            Some((shown.node, *shown.morphs.get(&place.key)?))
        })
    });
    let mesh = lids.and_then(|lids| lids.into_iter().flatten().next());
    fields.set("eyelidType", if mesh.is_some() { 2 } else { 0 });
    if let (Some(lids), Some((node, _))) = (lids, mesh) {
        if lids.iter().flatten().any(|(other, _)| *other != node) {
            assets.lose("the eyelids lie in several parts, and VRChat moves one of them");
        }
        let morphs = lids.map(|lid| match lid {
            Some((held, morph)) if held == node => morph as i32,
            _ => -1,
        });
        fields
            .set(
                "eyelidsSkinnedMesh",
                prefab.borrow(avatar.renderer(node), avatar.path(node)),
            )
            .set("eyelidsBlendshapes", UnityYaml::packed(&morphs));
    }
    fields
}

const COLLIDERS: [(&str, HumanBone); 14] = [
    ("collider_head", HumanBone::Head),
    ("collider_torso", HumanBone::Chest),
    ("collider_footR", HumanBone::RightFoot),
    ("collider_footL", HumanBone::LeftFoot),
    ("collider_handR", HumanBone::RightHand),
    ("collider_handL", HumanBone::LeftHand),
    ("collider_fingerIndexL", HumanBone::LeftIndexProximal),
    ("collider_fingerMiddleL", HumanBone::LeftMiddleProximal),
    ("collider_fingerRingL", HumanBone::LeftRingProximal),
    ("collider_fingerLittleL", HumanBone::LeftLittleProximal),
    ("collider_fingerIndexR", HumanBone::RightIndexProximal),
    ("collider_fingerMiddleR", HumanBone::RightMiddleProximal),
    ("collider_fingerRingR", HumanBone::RightRingProximal),
    ("collider_fingerLittleR", HumanBone::RightLittleProximal),
];

fn colliders(avatar: &Avatar, prefab: &mut Prefab, target: &VrchatTarget, fields: &mut Record) {
    for (name, human) in COLLIDERS {
        let held = target.colliders.0.get(&human);
        let (state, node, position, turn, radius, height) = match held {
            None | Some(ColliderUse::Automatic) => continue,
            Some(ColliderUse::Disabled) => (2, None, Vec3::ZERO, Quat::IDENTITY, 0.0, 0.0),
            Some(ColliderUse::Custom {
                bone,
                position,
                rotation,
                radius,
                height,
            }) => {
                let place = bone.resolved(&Scope::Owner(Owner::Body));
                let node = avatar.built.rig.get(&place).copied();
                (1, node, *position, *rotation, *radius, *height)
            }
        };
        let transform = match node {
            Some(node) => prefab.borrow(ModelObject::Transform, avatar.path(node)),
            None => UnityYaml::object(0),
        };
        let mut collider = Record::default();
        collider
            .set("isMirrored", 0)
            .set("state", state)
            .set("transform", transform)
            .set("radius", radius)
            .set("height", height)
            .set("position", point(position))
            .set("rotation", rotation(turn));
        fields.set(name, collider.into_yaml());
    }
}
