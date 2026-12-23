use std::collections::{BTreeMap, BTreeSet};

use glam::{Quat, Vec3};
use rikka_model_core::{ImageId, MaterialId, NodeId, Transform};
use rikka_rk3d::{
    Axes, Collider, ColliderShape, ConstraintSource, ConstraintStage, Contact, ContactContent,
    ContactShape, Curve, CurveKey, ElementRef, Expression, EyeLook, Eyelids, Immobile, KeyMaker,
    LilToon, LilToonTexture, Limit, LimitKind, LipSync, LookRotations, MorphBind, MultiChild,
    ParentSource, Permission, PhysBone, PhysBoneIntegration, PhysBoneVersion, Receiver,
    ReceiverKind, Role, Rule, StandardColliders, Swing, SwingJoint, Viseme, VrchatTarget, WorldUp,
};
use rikka_unity::{
    ConstraintKind, UnityAvatar, UnityComponent, UnityComponentKind, UnityFields, UnityValue,
};
use rustc_hash::FxHashMap;

use super::Reading;
use super::material::{filtering, from_home, wrapping};
use crate::unity_axes::{from_euler, point, rotation};
use crate::unity_names::{BUILT_IN, ConstraintNames, VRC};

const AFFECTS: [&str; 3] = ["X", "Y", "Z"];
const AVATAR_CONTENT: i64 = 1;
const WORLD_CONTENT: i64 = 2;

fn curve(fields: &UnityFields, name: &str) -> Curve {
    Curve {
        value: fields.number(name).unwrap_or(0.0),
        keys: keys(fields, &format!("{name}Curve")),
    }
}

fn keys(fields: &UnityFields, name: &str) -> Vec<CurveKey> {
    let mut keys: Vec<CurveKey> = fields
        .fields(name)
        .map(|curve| curve.items("m_Curve"))
        .unwrap_or_default()
        .iter()
        .filter_map(|key| match key {
            UnityValue::Fields(key) => Some(CurveKey {
                time: key.number("time")?,
                value: key.number("value")?,
                in_slope: finite(key.number("inSlope")),
                out_slope: finite(key.number("outSlope")),
            }),
            _ => None,
        })
        .collect();
    keys.dedup_by(|later, earlier| later.time <= earlier.time);
    keys
}

fn finite(value: Option<f32>) -> f32 {
    value.filter(|value| value.is_finite()).unwrap_or(0.0)
}

fn permission(fields: &UnityFields, name: &str, filter: &str) -> Permission {
    match fields.integer(name) {
        Some(0) => Permission::NOBODY,
        Some(2) => {
            let filter = fields.fields(filter);
            let may = |who: &str| filter.and_then(|filter| filter.flag(who)).unwrap_or(true);
            Permission {
                myself: may("allowSelf"),
                others: may("allowOthers"),
            }
        }
        _ => Permission::EVERYONE,
    }
}

impl Reading<'_> {
    pub(super) fn read_unity(&mut self) {
        let model = self.model;
        let Some(source) = model.extensions.get::<UnityAvatar>() else {
            return;
        };
        let mut colliders: FxHashMap<usize, ElementRef> = FxHashMap::default();
        for (index, component) in source.components.iter().enumerate() {
            if component.kind == UnityComponentKind::PhysBoneCollider
                && let Some(place) = self.unity_collider(component)
            {
                colliders.insert(index, place);
            }
        }
        for (index, component) in source.components.iter().enumerate() {
            match component.kind {
                UnityComponentKind::PhysBone => self.physbone(component, &colliders),
                UnityComponentKind::ContactSender | UnityComponentKind::ContactReceiver => {
                    self.contact(component);
                }
                UnityComponentKind::VrcConstraint(kind) => {
                    self.unity_constraint(index, kind, component, &VRC);
                }
                UnityComponentKind::BuiltInConstraint(kind) => {
                    self.unity_constraint(index, kind, component, &BUILT_IN);
                }
                UnityComponentKind::AvatarDescriptor => self.descriptor(component),
                UnityComponentKind::PhysBoneCollider => {}
            }
        }
    }

    fn held(component: &UnityComponent) -> Option<(NodeId, Transform)> {
        let root = component.fields.placed("rootTransform");
        root.or_else(|| Some((component.node?, component.offset)))
    }

    fn placed(&self, fields: &UnityFields, offset: &Transform, at: usize) -> (Vec3, Quat) {
        let own = Transform {
            translation: fields.vector("position").unwrap_or(Vec3::ZERO),
            rotation: fields.rotation("rotation").unwrap_or(Quat::IDENTITY),
            scale: Vec3::ONE,
        };
        let whole = Transform::from_matrix(offset.to_matrix() * own.to_matrix());
        (
            self.bones.local_point(at, point(whole.translation)),
            rotation(whole.rotation).normalize(),
        )
    }

    fn unity_collider(&mut self, component: &UnityComponent) -> Option<ElementRef> {
        let fields = &component.fields;
        let (node, offset) = Self::held(component)?;
        let at = self.bones.index(node)?;
        let (center, turn) = self.placed(fields, &offset, at);
        let radius = self
            .bones
            .local_length(at, fields.number("radius").unwrap_or(0.0));
        let height = self
            .bones
            .local_length(at, fields.number("height").unwrap_or(0.0));
        let shape = match fields.integer("shapeType") {
            Some(1) => {
                let reach = turn * Vec3::Y * (height / 2.0 - radius).max(0.0);
                ColliderShape::Capsule {
                    start: center - reach,
                    end: center + reach,
                    radius,
                }
            }
            Some(2) => ColliderShape::Plane {
                center,
                normal: turn * Vec3::Y,
            },
            _ => ColliderShape::Sphere { center, radius },
        };
        let key = self.bones.key(at).clone();
        let collider = Collider {
            bone: match self.bones.owners[at] {
                Some(_) => ElementRef::local(key.clone()),
                None => ElementRef::body(key.clone()),
            },
            key,
            name: self.model.node(node).name.clone(),
            shape,
            inside: fields.flag("insideBounds").unwrap_or(false),
            global: fields.flag("isGlobalCollider").unwrap_or(false),
            bones_as_spheres: fields.flag("bonesAsSpheres").unwrap_or(false),
            groups: Vec::new(),
        };
        Some(self.add_collider(at, collider))
    }

    fn physbone(&mut self, component: &UnityComponent, colliders: &FxHashMap<usize, ElementRef>) {
        let fields = &component.fields;
        let Some((root, _)) = Self::held(component) else {
            return;
        };
        let Some(first) = self.bones.index(root) else {
            return;
        };
        let ignored: BTreeSet<usize> = fields
            .nodes("ignoreTransforms")
            .filter_map(|node| self.bones.index(node))
            .collect();
        let bones: Vec<usize> = (first..self.bones.len())
            .filter(|&at| {
                let chain: Vec<usize> =
                    std::iter::successors(Some(at), |&bone| self.bones.parent(bone))
                        .take(self.bones.len())
                        .collect();
                chain
                    .iter()
                    .position(|&bone| bone == first)
                    .is_some_and(|root| !chain[..root].iter().any(|bone| ignored.contains(bone)))
            })
            .collect();
        let limit = Limit {
            kind: match fields.integer("limitType") {
                Some(1) => LimitKind::Angle,
                Some(2) => LimitKind::Hinge,
                Some(3) => LimitKind::Polar,
                _ => LimitKind::None,
            },
            max_angle_x: curve(fields, "maxAngleX"),
            max_angle_z: curve(fields, "maxAngleZ"),
            rotation: fields.vector("limitRotation").unwrap_or(Vec3::ZERO),
            rotation_x_keys: keys(fields, "limitRotationXCurve"),
            rotation_y_keys: keys(fields, "limitRotationYCurve"),
            rotation_z_keys: keys(fields, "limitRotationZCurve"),
        };
        let radius = curve(fields, "radius");
        let physbone = PhysBone {
            version: match fields.integer("version") {
                Some(0) => PhysBoneVersion::V1_0,
                _ => PhysBoneVersion::V1_1,
            },
            integration: match fields.integer("integrationType") {
                Some(1) => PhysBoneIntegration::Advanced,
                _ => PhysBoneIntegration::Simplified,
            },
            ignored: ignored.iter().map(|&at| self.bones.place(at)).collect(),
            ignore_other_physbones: fields.flag("ignoreOtherPhysBones").unwrap_or(true),
            endpoint: self.bones.local_point(
                first,
                point(fields.vector("endpointPosition").unwrap_or(Vec3::ZERO)),
            ),
            multi_child: match fields.integer("multiChildType") {
                Some(1) => MultiChild::First,
                Some(2) => MultiChild::Average,
                _ => MultiChild::Ignore,
            },
            pull: curve(fields, "pull"),
            spring: curve(fields, "spring"),
            stiffness: curve(fields, "stiffness"),
            gravity: curve(fields, "gravity"),
            gravity_falloff: curve(fields, "gravityFalloff"),
            immobile_kind: match fields.integer("immobileType") {
                Some(1) => Immobile::World,
                _ => Immobile::AllMotion,
            },
            immobile: curve(fields, "immobile"),
            collision: permission(fields, "allowCollision", "collisionFilter"),
            radius_keys: radius.keys,
            limit,
            grabbing: permission(fields, "allowGrabbing", "grabFilter"),
            posing: permission(fields, "allowPosing", "poseFilter"),
            snap_to_hand: fields.flag("snapToHand").unwrap_or(false),
            grab_movement: fields.number("grabMovement").unwrap_or(0.5),
            max_stretch: curve(fields, "maxStretch"),
            max_squish: curve(fields, "maxSquish"),
            stretch_motion: curve(fields, "stretchMotion"),
            animated: fields.flag("isAnimated").unwrap_or(false),
            reset_when_disabled: fields.flag("resetWhenDisabled").unwrap_or(false),
            parameter: fields
                .text("parameter")
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
        };
        let name = self.model.node(root).name.clone();
        let swing = Swing {
            key: self.bones.key(first).clone(),
            name,
            joints: bones
                .iter()
                .map(|&at| SwingJoint::new(ElementRef::local(self.bones.key(at).clone())))
                .collect(),
            radius: self.bones.local_length(first, radius.value),
            colliders: fields
                .components("colliders")
                .filter_map(|collider| colliders.get(&collider).cloned())
                .collect(),
            vrm: None,
            physbone: Some(physbone),
        };
        self.add_swing(&bones, swing);
    }

    fn contact(&mut self, component: &UnityComponent) {
        let fields = &component.fields;
        let Some((node, offset)) = Self::held(component) else {
            return;
        };
        let Some(at) = self.bones.index(node) else {
            return;
        };
        let Some(place) = self.part_for(at) else {
            return;
        };
        let bone = self.seen(at, &rikka_rk3d::Scope::Part(place.clone()));
        let (position, turn) = self.placed(fields, &offset, at);
        let length = |name: &str| {
            self.bones
                .local_length(at, fields.number(name).unwrap_or(0.0))
        };
        let shape = match fields.integer("shapeType") {
            Some(1) => ContactShape::Capsule {
                radius: length("radius"),
                height: length("height"),
            },
            Some(2) => ContactShape::Box {
                size: fields.vector("size").unwrap_or(Vec3::ONE) * self.bones.local_length(at, 1.0),
            },
            _ => ContactShape::Sphere {
                radius: length("radius"),
            },
        };
        let receiver = (component.kind == UnityComponentKind::ContactReceiver).then(|| Receiver {
            kind: match fields.integer("receiverType") {
                Some(1) => ReceiverKind::OnEnter,
                Some(2) => ReceiverKind::Proximity,
                _ => ReceiverKind::Constant,
            },
            allow_self: fields.flag("allowSelf").unwrap_or(true),
            allow_others: fields.flag("allowOthers").unwrap_or(true),
            parameter: fields.text("parameter").unwrap_or_default().to_owned(),
            value: fields.number("value").unwrap_or(1.0),
            min_velocity: fields.number("minVelocity").unwrap_or(0.0),
        });
        let content = fields.integer("contentTypes").unwrap_or(AVATAR_CONTENT);
        let contact = Contact {
            key: self.bones.key(at).clone(),
            name: self.model.node(node).name.clone(),
            bone,
            shape,
            position,
            rotation: turn,
            tags: fields
                .items("collisionTags")
                .iter()
                .filter_map(|tag| match tag {
                    UnityValue::Text(tag) if !tag.is_empty() => Some(tag.clone()),
                    _ => None,
                })
                .collect(),
            content: [
                (ContactContent::Avatar, AVATAR_CONTENT),
                (ContactContent::World, WORLD_CONTENT),
            ]
            .into_iter()
            .filter(|(_, bit)| content & bit != 0)
            .map(|(content, _)| content)
            .collect(),
            local_only: fields.flag("localOnly").unwrap_or(false),
            receiver,
        };
        if let Some(part) = self.parts.get_mut(&place) {
            let held = &mut part.definition.contacts;
            let key = KeyMaker::with_taken(held.iter().map(|contact| &contact.key))
                .make(contact.key.as_str(), "contact");
            held.push(Contact { key, ..contact });
        }
    }

    fn unity_constraint(
        &mut self,
        order: usize,
        kind: ConstraintKind,
        component: &UnityComponent,
        names: &ConstraintNames,
    ) {
        let fields = &component.fields;
        if fields.flag(names.active) == Some(false) {
            return;
        }
        let node = fields.node("TargetTransform").or(component.node);
        let Some(at) = node.and_then(|node| self.bones.index(node)) else {
            return;
        };
        let sources = self.constraint_sources(fields, names);
        if sources.is_empty() || sources.iter().all(|source| source.bone == at) {
            return;
        }
        let axes = |prefix: &str| {
            let [x, y, z] =
                AFFECTS.map(|axis| fields.flag(&format!("{prefix}{axis}")).unwrap_or(true));
            Axes { x, y, z }
        };
        let vector = |name: &str| fields.vector(name).unwrap_or(Vec3::ZERO);
        let turn = |name: &str| from_euler(vector(name));
        let local = fields.flag("SolveInLocalSpace").unwrap_or(false);
        let freeze_to_world = fields.flag("FreezeToWorld").unwrap_or(false);
        let up = fields
            .node(names.up_object)
            .and_then(|node| self.bones.index(node));
        let weight = fields.number(names.weight).unwrap_or(1.0);
        let length = |vector: Vec3| self.bones.local_point(at, point(vector));
        let position_at_rest = length(vector(names.position_at_rest));
        let position_offset = length(vector(names.position_offset));
        let plain = |seen: &dyn Fn(usize) -> ElementRef| -> Vec<ConstraintSource> {
            sources
                .iter()
                .map(|source| ConstraintSource {
                    bone: seen(source.bone),
                    weight: source.weight,
                })
                .collect()
        };
        self.add_constraint(
            at,
            order as i32,
            ConstraintStage::BeforePhysics,
            weight,
            |seen| match kind {
                ConstraintKind::Position => Rule::Position {
                    sources: plain(seen),
                    axes: axes(names.position_axes),
                    at_rest: position_at_rest,
                    offset: position_offset,
                    local,
                    freeze_to_world,
                },
                ConstraintKind::Rotation => Rule::Rotation {
                    sources: plain(seen),
                    axes: axes(names.rotation_axes),
                    at_rest: turn(names.rotation_at_rest),
                    offset: turn(names.rotation_offset),
                    local,
                    freeze_to_world,
                },
                ConstraintKind::Scale => Rule::Scale {
                    sources: plain(seen),
                    axes: axes(names.scale_axes),
                    at_rest: fields.vector(names.scale_at_rest).unwrap_or(Vec3::ONE),
                    offset: fields.vector(names.scale_offset).unwrap_or(Vec3::ONE),
                    local,
                    freeze_to_world,
                },
                ConstraintKind::Parent => Rule::Parent {
                    sources: sources
                        .iter()
                        .map(|source| ParentSource {
                            bone: seen(source.bone),
                            weight: source.weight,
                            position_offset: point(source.position_offset),
                            rotation_offset: from_euler(source.rotation_offset),
                        })
                        .collect(),
                    position_axes: axes(names.position_axes),
                    rotation_axes: axes(names.rotation_axes),
                    position_at_rest,
                    rotation_at_rest: turn(names.rotation_at_rest),
                    local,
                    freeze_to_world,
                },
                ConstraintKind::Aim => Rule::Aim {
                    sources: plain(seen),
                    axes: axes(names.rotation_axes),
                    aim_axis: point(vector(names.aim_axis)),
                    up_axis: point(vector(names.up_axis)),
                    world_up: match (fields.integer(names.up_kind), up) {
                        (Some(1), Some(up)) => WorldUp::Bone { bone: seen(up) },
                        (Some(2), Some(up)) => WorldUp::BoneAxis {
                            bone: seen(up),
                            axis: point(vector(names.up_vector)),
                        },
                        (Some(3), _) => WorldUp::Vector {
                            direction: point(vector(names.up_vector)),
                        },
                        (Some(4), _) => WorldUp::None,
                        _ => WorldUp::Scene,
                    },
                    at_rest: turn(names.rotation_at_rest),
                    offset: turn(names.rotation_offset),
                    local,
                    freeze_to_world,
                },
                ConstraintKind::LookAt => Rule::LookAt {
                    sources: plain(seen),
                    roll: fields.number(names.roll).unwrap_or(0.0),
                    up: up
                        .filter(|_| fields.flag(names.uses_up).unwrap_or(false))
                        .map(seen),
                    at_rest: turn(names.rotation_at_rest),
                    offset: turn(names.rotation_offset),
                    local,
                    freeze_to_world,
                },
            },
        );
    }

    fn constraint_sources(&self, fields: &UnityFields, names: &ConstraintNames) -> Vec<Pull> {
        let listed: Vec<&UnityFields> = match fields.get(names.sources) {
            Some(UnityValue::List(items)) => items.iter().filter_map(as_fields).collect(),
            Some(UnityValue::Fields(items)) => items.values().filter_map(as_fields).collect(),
            _ => Vec::new(),
        };
        let offsets = |name: &str, at: usize| {
            fields.items(name).get(at).and_then(as_fields).map(|held| {
                Vec3::new(
                    held.number("x").unwrap_or(0.0),
                    held.number("y").unwrap_or(0.0),
                    held.number("z").unwrap_or(0.0),
                )
            })
        };
        listed
            .into_iter()
            .enumerate()
            .filter_map(|(at, source)| {
                let bone = self.bones.index(source.node(names.source)?)?;
                let own = |name: &str| source.vector(name).unwrap_or(Vec3::ZERO);
                Some(Pull {
                    bone,
                    weight: source.number(names.source_weight).unwrap_or(1.0),
                    position_offset: offsets("m_TranslationOffsets", at)
                        .unwrap_or_else(|| own("ParentPositionOffset")),
                    rotation_offset: offsets("m_RotationOffsets", at)
                        .unwrap_or_else(|| own("ParentRotationOffset")),
                })
            })
            .filter(|pull| pull.weight > 0.0)
            .collect()
    }

    fn descriptor(&mut self, component: &UnityComponent) {
        let fields = &component.fields;
        let lip_sync = match fields.integer("lipSync") {
            Some(1) => LipSync::JawBone,
            Some(2) => LipSync::JawMorph,
            Some(3) => LipSync::Visemes,
            _ => LipSync::None,
        };
        if lip_sync == LipSync::Visemes
            && let Some(mesh) = fields.node("VisemeSkinnedMesh")
        {
            self.visemes(mesh, fields.items("VisemeBlendShapes"));
        }
        let eyes = fields
            .flag("enableEyeLook")
            .unwrap_or(false)
            .then(|| fields.fields("customEyeLookSettings"))
            .flatten()
            .map(|eyes| self.eyes(eyes));
        self.document.targets.vrchat = Some(VrchatTarget {
            viewpoint: point(fields.vector("ViewPosition").unwrap_or(Vec3::ZERO)),
            lip_sync,
            eyes,
            colliders: StandardColliders::default(),
            face_tracking: false,
            rank: None,
            mobile_rank: None,
            menu: None,
        });
    }

    fn named_morph(&self, node: NodeId, name: &str) -> Vec<MorphBind> {
        let target = self.model.node(node).mesh.and_then(|mesh| {
            self.model
                .mesh(mesh)
                .morph_targets
                .iter()
                .position(|target| target.name == name)
        });
        target
            .map(|target| self.morph_binds(node, target as u32, 1.0))
            .unwrap_or_default()
    }

    fn visemes(&mut self, node: NodeId, names: &[UnityValue]) {
        for (sound, name) in Viseme::ALL.into_iter().zip(names) {
            let UnityValue::Text(name) = name else {
                continue;
            };
            let morphs = self.named_morph(node, name);
            if morphs.is_empty() {
                continue;
            }
            let key = self.expressions.make(name, "viseme");
            self.document.body.expressions.push(Expression {
                roles: vec![Role::Viseme { sound }],
                morphs,
                ..Expression::new(key, name.clone())
            });
        }
    }

    fn eyes(&self, fields: &UnityFields) -> EyeLook {
        let turns = |side: &str| {
            let turn = |name: &str| {
                fields
                    .fields(name)
                    .and_then(|held| held.rotation(side))
                    .map_or(Quat::IDENTITY, |turn| rotation(turn).normalize())
            };
            LookRotations {
                straight: turn("eyesLookingStraight"),
                up: turn("eyesLookingUp"),
                down: turn("eyesLookingDown"),
                left: turn("eyesLookingLeft"),
                right: turn("eyesLookingRight"),
            }
        };
        let movement = fields.fields("eyeMovement");
        let number = |name: &str| {
            movement
                .and_then(|movement| movement.number(name))
                .unwrap_or(0.5)
        };
        let eyelids = fields
            .node("eyelidsSkinnedMesh")
            .filter(|_| fields.integer("eyelidType") == Some(2))
            .map(|node| {
                let morphs = packed(fields.text("eyelidsBlendshapes").unwrap_or_default());
                let morph = |at: usize| {
                    let index = u32::try_from(*morphs.get(at)?).ok()?;
                    let bind = self.morph_binds(node, index, 1.0).into_iter().next()?;
                    Some(bind.morph)
                };
                Eyelids {
                    blink: morph(0),
                    looking_up: morph(1),
                    looking_down: morph(2),
                }
            });
        EyeLook {
            left_eye: turns("left"),
            right_eye: turns("right"),
            excitement: number("excitement"),
            confidence: number("confidence"),
            eyelids,
        }
    }

    pub(super) fn liltoon(
        &self,
        material: MaterialId,
        place: &ElementRef,
        images: &FxHashMap<ImageId, ElementRef>,
    ) -> Option<LilToon> {
        let source = self.model.extensions.get::<UnityAvatar>()?;
        let (_, held) = source.materials.iter().find(|(id, _)| *id == material)?;
        let textures: BTreeMap<String, LilToonTexture> = held
            .textures
            .iter()
            .filter_map(|texture| {
                let texture_use = LilToonTexture {
                    image: from_home(images.get(&texture.image)?, place),
                    offset: texture.offset,
                    scale: texture.scale,
                    wrap_u: wrapping(texture.sampler.wrap_u),
                    wrap_v: wrapping(texture.sampler.wrap_v),
                    filter: filtering(texture.sampler.filter),
                };
                Some((texture.name.clone(), texture_use))
            })
            .collect();
        Some(LilToon {
            shader: held.shader.clone(),
            render_queue: held.queue,
            keywords: held.keywords.clone(),
            numbers: held
                .numbers
                .iter()
                .filter(|(_, value)| value.is_finite())
                .cloned()
                .collect(),
            colors: held
                .colors
                .iter()
                .filter(|(_, value)| value.is_finite())
                .cloned()
                .collect(),
            textures,
        })
    }
}

fn packed(text: &str) -> Vec<i32> {
    let digits: Vec<u32> = text
        .chars()
        .filter_map(|digit| digit.to_digit(16))
        .collect();
    let (pairs, _) = digits.as_chunks::<2>();
    let bytes: Vec<u8> = pairs
        .iter()
        .map(|[high, low]| (high * 16 + low) as u8)
        .collect();
    let (numbers, _) = bytes.as_chunks();
    numbers
        .iter()
        .map(|number| i32::from_le_bytes(*number))
        .collect()
}

fn as_fields(value: &UnityValue) -> Option<&UnityFields> {
    match value {
        UnityValue::Fields(fields) => Some(fields),
        _ => None,
    }
}

struct Pull {
    bone: usize,
    weight: f32,
    position_offset: Vec3,
    rotation_offset: Vec3,
}
