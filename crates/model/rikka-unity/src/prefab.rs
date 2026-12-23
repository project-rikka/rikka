use rikka_model_core::Transform;
use rikka_model_core::glam::{Quat, Vec3};
use rustc_hash::FxHashMap;

use crate::asset::{Guid, Reference, local_id};
use crate::component::{RawComponent, RawTransform, UnityComponentKind};
use crate::yaml::{self, Value};

const TRANSFORM: u32 = 4;
const PREFAB_INSTANCE: u32 = 1001;
const MONO_BEHAVIOUR: u32 = 114;
const ROTATION_CONSTRAINT: u32 = 1_818_360_610;
const SOURCE_KEYS: [&str; 2] = ["m_SourcePrefab", "m_ParentPrefab"];
const PERCENT: f32 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    Active(bool),
    Enabled(bool),
    BlendShape { index: usize, weight: f32 },
}

impl Change {
    fn read(property: &str, value: &str) -> Option<Self> {
        let switched = || value.trim().parse::<f32>().ok().map(|value| value != 0.0);
        match property {
            "m_IsActive" => switched().map(Self::Active),
            "m_Enabled" => switched().map(Self::Enabled),
            _ => {
                let index = property
                    .strip_prefix("m_BlendShapeWeights.Array.data[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()?;
                Some(Self::BlendShape {
                    index,
                    weight: value.trim().parse::<f32>().ok()? / PERCENT,
                })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Instance {
    pub(crate) source: Guid,
    pub(crate) changes: Vec<(Reference, Change)>,
    pub(crate) removed: Vec<Reference>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Swing {
    pub(crate) root: i64,
    pub(crate) ignored: Vec<i64>,
    pub(crate) forks_stay: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    pub(crate) owner: i64,
    pub(crate) source: i64,
    pub(crate) weight: f32,
    pub(crate) axes: [bool; 3],
}

#[derive(Default)]
pub(crate) struct Prefab {
    borrowed: FxHashMap<i64, Reference>,
    pub(crate) instances: Vec<Instance>,
    pub(crate) swings: Vec<Swing>,
    pub(crate) turns: Vec<Turn>,
    pub(crate) components: Vec<RawComponent>,
    pub(crate) transforms: Vec<RawTransform>,
}

impl Prefab {
    pub(crate) fn parse(text: &str) -> Self {
        let mut prefab = Self::default();
        for (tag, document) in yaml::tagged(text) {
            let (Some(tag), [(_, body)]) = (tag, document.entries()) else {
                continue;
            };
            if tag.stripped {
                if let Some(origin) = body
                    .get("m_CorrespondingSourceObject")
                    .and_then(Reference::read)
                {
                    prefab.borrowed.insert(tag.id, origin);
                }
                continue;
            }
            let kind = match tag.class {
                MONO_BEHAVIOUR => UnityComponentKind::of_script(body),
                class => UnityComponentKind::of_class(class),
            };
            if let Some(kind) = kind.filter(|_| is_on(body, "m_Enabled"))
                && let Some(owner) = body.get("m_GameObject").and_then(local_id)
            {
                prefab.components.push(RawComponent {
                    id: tag.id,
                    owner,
                    kind,
                    body: body.clone(),
                });
            }
            match tag.class {
                TRANSFORM => prefab.transforms.extend(transform(tag.id, body)),
                PREFAB_INSTANCE => prefab.instances.extend(instance(body)),
                MONO_BEHAVIOUR if is_on(body, "m_Enabled") => {
                    prefab.swings.extend(swings(body));
                    prefab.turns.extend(scripted_turn(body));
                }
                ROTATION_CONSTRAINT if is_on(body, "m_Enabled") => {
                    prefab.turns.extend(built_in_turn(body));
                }
                _ => {}
            }
        }
        prefab
    }

    pub(crate) fn origin(&self, id: i64) -> Option<Reference> {
        self.borrowed.get(&id).copied()
    }
}

pub(crate) fn sources(text: &str) -> Vec<Guid> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = SOURCE_KEYS
                .iter()
                .find_map(|key| line.strip_prefix(key)?.strip_prefix(':'))?;
            let (_, guid) = rest.split_once("guid:")?;
            Guid::parse(guid.trim_start().get(..32)?)
        })
        .collect()
}

fn instance(body: &Value) -> Option<Instance> {
    let source = SOURCE_KEYS
        .iter()
        .find_map(|key| body.get(key))
        .and_then(Reference::read)?
        .guid;
    let modification = body.get("m_Modification");
    let listed = |name: &str| {
        modification
            .and_then(|modification| modification.get(name))
            .map(Value::items)
            .unwrap_or_default()
    };
    Some(Instance {
        source,
        changes: listed("m_Modifications")
            .iter()
            .filter_map(|entry| {
                let target = Reference::read(entry.get("target")?)?;
                let change = Change::read(
                    entry.get("propertyPath")?.text()?,
                    entry.get("value")?.text()?,
                )?;
                Some((target, change))
            })
            .collect(),
        removed: listed("m_RemovedGameObjects")
            .iter()
            .filter_map(Reference::read)
            .collect(),
    })
}

fn transform(id: i64, body: &Value) -> Option<RawTransform> {
    let number = |name: &str, axis: &str| {
        body.get(name)
            .and_then(|vector| vector.get(axis))
            .and_then(Value::number)
    };
    let vector = |name: &str, missing: f32| {
        Vec3::new(
            number(name, "x").unwrap_or(missing),
            number(name, "y").unwrap_or(missing),
            number(name, "z").unwrap_or(missing),
        )
    };
    let turn = vector("m_LocalRotation", 0.0);
    Some(RawTransform {
        id,
        object: body.get("m_GameObject").and_then(local_id)?,
        father: body.get("m_Father").and_then(local_id).unwrap_or(0),
        local: Transform {
            translation: vector("m_LocalPosition", 0.0),
            rotation: Quat::from_xyzw(
                turn.x,
                turn.y,
                turn.z,
                number("m_LocalRotation", "w").unwrap_or(1.0),
            ),
            scale: vector("m_LocalScale", 1.0),
        },
    })
}

fn swings(body: &Value) -> Vec<Swing> {
    let owner = body.get("m_GameObject").and_then(local_id);
    let ids = |name: &str| -> Vec<i64> {
        body.get(name)
            .map(Value::items)
            .unwrap_or_default()
            .iter()
            .filter_map(local_id)
            .collect()
    };
    let one = |name: &str| body.get(name).and_then(local_id);
    if body.get("pull").is_some() && body.get("ignoreTransforms").is_some() {
        let forks_stay = body.get("multiChildType").and_then(Value::integer) == Some(0);
        return one("rootTransform")
            .or(owner)
            .map(|root| Swing {
                root,
                ignored: ids("ignoreTransforms"),
                forks_stay,
            })
            .into_iter()
            .collect();
    }
    if body.get("m_Damping").is_some() && body.get("m_Elasticity").is_some() {
        let mut roots: Vec<i64> = one("m_Root").into_iter().chain(ids("m_Roots")).collect();
        roots.dedup();
        return roots
            .into_iter()
            .map(|root| Swing {
                root,
                ignored: ids("m_Exclusions"),
                forks_stay: true,
            })
            .collect();
    }
    Vec::new()
}

fn scripted_turn(body: &Value) -> Option<Turn> {
    let axes = ["AffectsRotationX", "AffectsRotationY", "AffectsRotationZ"];
    if body.get(axes[0]).is_none() || body.get("AffectsPositionX").is_some() {
        return None;
    }
    if !is_on(body, "IsActive") {
        return None;
    }
    let listed = body.get("Sources")?;
    let sources = listed
        .entries()
        .iter()
        .map(|(_, source)| source)
        .chain(listed.items());
    turn(
        body.get("TargetTransform")
            .and_then(local_id)
            .or_else(|| body.get("m_GameObject").and_then(local_id))?,
        sources.filter_map(|source| {
            Some((
                local_id(source.get("SourceTransform")?)?,
                source.get("Weight").and_then(Value::number).unwrap_or(1.0),
            ))
        }),
        body.get("GlobalWeight").and_then(Value::number),
        axes.map(|axis| is_on(body, axis)),
    )
}

fn built_in_turn(body: &Value) -> Option<Turn> {
    if !is_on(body, "m_IsContraintActive") {
        return None;
    }
    turn(
        body.get("m_GameObject").and_then(local_id)?,
        body.get("m_Sources")
            .map(Value::items)
            .unwrap_or_default()
            .iter()
            .filter_map(|source| {
                Some((
                    local_id(source.get("sourceTransform")?)?,
                    source.get("weight").and_then(Value::number).unwrap_or(1.0),
                ))
            }),
        body.get("m_Weight").and_then(Value::number),
        [
            "m_AffectRotationX",
            "m_AffectRotationY",
            "m_AffectRotationZ",
        ]
        .map(|axis| is_on(body, axis)),
    )
}

fn turn(
    owner: i64,
    sources: impl Iterator<Item = (i64, f32)>,
    weight: Option<f32>,
    axes: [bool; 3],
) -> Option<Turn> {
    let (source, share) = sources
        .filter(|(_, share)| *share > 0.0)
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    let weight = weight.unwrap_or(1.0) * share.min(1.0);
    (weight > 0.0 && axes.contains(&true)).then_some(Turn {
        owner,
        source,
        weight: weight.min(1.0),
        axes,
    })
}

fn is_on(body: &Value, name: &str) -> bool {
    body.get(name).and_then(Value::number) != Some(0.0)
}
