use glam::{Quat, Vec3};
use rikka_model_core::{MaterialId, NodeId};
use rikka_rk3d as rk3d;
use rikka_rk3d::{
    Axes, Bone, Collider, ColliderShape, Constraint, ConstraintSource, ConstraintStage, ElementRef,
    Expression, FirstPerson, Key, KeyMaker, LegacyUser, LegacyVrm, LookAt, LookAtKind, LookRange,
    MaterialBind, MaterialOperation, MaterialProperty, MorphBind, Owner, Role, Rule, Scope,
    Suppression, Swing, SwingJoint, TextureBind, Viseme, VrmMeta, VrmSpring, VrmTarget, WorldUp,
};
use rikka_vrm::{self as vrm, ExtendedColliders, Vrm, VrmLegacy};
use rustc_hash::FxHashMap;

use super::Reading;

impl Reading<'_> {
    pub(super) fn read_vrm(&mut self) {
        let model = self.model;
        let Some(source) = model.extensions.get::<Vrm>() else {
            return;
        };
        if !source.meta.authors.is_empty() {
            self.document.info.authors.clone_from(&source.meta.authors);
        }
        let legacy = model.extensions.get::<VrmLegacy>();
        let keys = self.vrm_expressions(source);
        let look_at = &source.look_at;
        let range = |range: vrm::RangeMap| LookRange {
            input_max_degrees: range.input_max_degrees,
            output_scale: range.output_scale,
        };
        let target = VrmTarget {
            meta: self.meta(&source.meta),
            look_at: Some(LookAt {
                kind: match look_at.kind {
                    vrm::LookAtKind::Bone => LookAtKind::Bone,
                    vrm::LookAtKind::Expression => LookAtKind::Expression,
                },
                offset_from_head: look_at.offset_from_head,
                horizontal_inner: range(look_at.horizontal_inner),
                horizontal_outer: range(look_at.horizontal_outer),
                vertical_down: range(look_at.vertical_down),
                vertical_up: range(look_at.vertical_up),
            }),
            first_person: source
                .first_person
                .iter()
                .flat_map(|annotation| {
                    let kind = match annotation.kind {
                        vrm::FirstPersonKind::Auto => FirstPerson::Auto,
                        vrm::FirstPersonKind::Both => FirstPerson::Both,
                        vrm::FirstPersonKind::ThirdPersonOnly => FirstPerson::ThirdPersonOnly,
                        vrm::FirstPersonKind::FirstPersonOnly => FirstPerson::FirstPersonOnly,
                    };
                    self.nodes
                        .get(&annotation.node)
                        .into_iter()
                        .flatten()
                        .map(move |part| (part.clone(), kind))
                })
                .collect(),
            legacy: legacy.map(|legacy| self.legacy(legacy, &keys)),
        };
        self.document.targets.vrm = Some(target);
        self.vrm_springs(source, model.extensions.get::<ExtendedColliders>());
        self.vrm_constraints(source);
    }

    fn meta(&self, meta: &vrm::Meta) -> VrmMeta {
        VrmMeta {
            version: meta.version.clone(),
            copyright: meta.copyright.clone(),
            contact: meta.contact.clone(),
            references: meta.references.clone(),
            third_party_licenses: meta.third_party_licenses.clone(),
            thumbnail: meta
                .thumbnail
                .and_then(|image| self.images.get(&image).cloned()),
            license_url: meta.license_url.clone(),
            other_license_url: meta.other_license_url.clone(),
            avatar_permission: match meta.avatar_permission {
                vrm::AvatarPermission::OnlyAuthor => rk3d::AvatarPermission::OnlyAuthor,
                vrm::AvatarPermission::OnlySeparatelyLicensedPerson => {
                    rk3d::AvatarPermission::OnlySeparatelyLicensedPerson
                }
                vrm::AvatarPermission::Everyone => rk3d::AvatarPermission::Everyone,
            },
            commercial_usage: match meta.commercial_usage {
                vrm::CommercialUsage::PersonalNonProfit => rk3d::CommercialUsage::PersonalNonProfit,
                vrm::CommercialUsage::PersonalProfit => rk3d::CommercialUsage::PersonalProfit,
                vrm::CommercialUsage::Corporation => rk3d::CommercialUsage::Corporation,
            },
            credit_notation: match meta.credit_notation {
                vrm::CreditNotation::Required => rk3d::CreditNotation::Required,
                vrm::CreditNotation::Unnecessary => rk3d::CreditNotation::Unnecessary,
            },
            modification: match meta.modification {
                vrm::Modification::Prohibited => rk3d::Modification::Prohibited,
                vrm::Modification::AllowModification => rk3d::Modification::AllowModification,
                vrm::Modification::AllowModificationRedistribution => {
                    rk3d::Modification::AllowModificationRedistribution
                }
            },
            allow_redistribution: meta.allow_redistribution,
            allow_excessively_violent_usage: meta.allow_excessively_violent_usage,
            allow_excessively_sexual_usage: meta.allow_excessively_sexual_usage,
            allow_political_or_religious_usage: meta.allow_political_or_religious_usage,
            allow_antisocial_or_hate_usage: meta.allow_antisocial_or_hate_usage,
        }
    }

    pub(super) fn morph_binds(&self, node: NodeId, target: u32, weight: f32) -> Vec<MorphBind> {
        self.morphs
            .get(&(node, target))
            .into_iter()
            .flatten()
            .map(|place| MorphBind {
                morph: place.part.element(place.morph.clone()),
                weight,
            })
            .collect()
    }

    pub(super) fn material_place(&self, material: MaterialId) -> Option<ElementRef> {
        self.materials.get(&material).cloned()
    }

    fn vrm_expressions(&mut self, source: &Vrm) -> FxHashMap<vrm::ExpressionName, Key> {
        let mut keys = FxHashMap::default();
        for (index, held) in source.expressions.iter().enumerate() {
            let name = held.name.as_str();
            let key = self
                .expressions
                .make(name, &format!("expression-{}", index + 1));
            keys.insert(held.name.clone(), key.clone());
            let preset = held.name.preset();
            let mut roles: Vec<Role> = preset
                .map(|preset| Role::Vrm {
                    preset: preset.name().to_owned(),
                })
                .into_iter()
                .collect();
            let sound = preset.and_then(|preset| {
                Some(match preset {
                    vrm::ExpressionPreset::Aa => Viseme::Aa,
                    vrm::ExpressionPreset::Ih => Viseme::Ih,
                    vrm::ExpressionPreset::Ou => Viseme::Ou,
                    vrm::ExpressionPreset::Ee => Viseme::E,
                    vrm::ExpressionPreset::Oh => Viseme::Oh,
                    _ => return None,
                })
            });
            roles.extend(sound.map(|sound| Role::Viseme { sound }));
            let suppression = |held: vrm::ExpressionOverride| match held {
                vrm::ExpressionOverride::None => Suppression::None,
                vrm::ExpressionOverride::Block => Suppression::Block,
                vrm::ExpressionOverride::Blend => Suppression::Blend,
            };
            let expression = Expression {
                roles,
                binary: held.is_binary,
                blink: suppression(held.override_blink),
                look_at: suppression(held.override_look_at),
                mouth: suppression(held.override_mouth),
                morphs: held
                    .morph_binds
                    .iter()
                    .flat_map(|bind| self.morph_binds(bind.node, bind.index, bind.weight))
                    .collect(),
                materials: held
                    .material_color_binds
                    .iter()
                    .filter_map(|bind| {
                        Some(MaterialBind {
                            material: Some(self.material_place(bind.material)?),
                            property: match bind.color {
                                vrm::MaterialColor::Base => MaterialProperty::BaseColor,
                                vrm::MaterialColor::Emissive => MaterialProperty::EmissiveColor,
                                vrm::MaterialColor::Shade => MaterialProperty::ShadeColor,
                                vrm::MaterialColor::Matcap => MaterialProperty::MatcapColor,
                                vrm::MaterialColor::Rim => MaterialProperty::RimColor,
                                vrm::MaterialColor::Outline => MaterialProperty::OutlineColor,
                            },
                            operation: MaterialOperation::Target,
                            value: bind.value.to_array().to_vec(),
                        })
                    })
                    .collect(),
                textures: held
                    .texture_transform_binds
                    .iter()
                    .filter_map(|bind| {
                        Some(TextureBind {
                            material: self.material_place(bind.material)?,
                            offset: bind.offset,
                            scale: bind.scale,
                        })
                    })
                    .collect(),
                ..Expression::new(key, name)
            };
            self.document.body.expressions.push(expression);
        }
        keys
    }

    fn legacy(&self, legacy: &VrmLegacy, keys: &FxHashMap<vrm::ExpressionName, Key>) -> LegacyVrm {
        let license = &legacy.license;
        let humanoid = legacy.humanoid;
        LegacyVrm {
            allowed_user: match license.allowed_user {
                vrm::LegacyUser::OnlyAuthor => LegacyUser::OnlyAuthor,
                vrm::LegacyUser::ExplicitlyLicensedPerson => LegacyUser::ExplicitlyLicensedPerson,
                vrm::LegacyUser::Everyone => LegacyUser::Everyone,
            },
            violent_usage: license.violent_usage,
            sexual_usage: license.sexual_usage,
            commercial_usage: license.commercial_usage,
            other_permission_url: license.other_permission_url.clone(),
            license: license.license.name().to_owned(),
            other_license_url: license.other_license_url.clone(),
            muscles: rk3d::Muscles {
                arm_stretch: humanoid.arm_stretch,
                leg_stretch: humanoid.leg_stretch,
                upper_arm_twist: humanoid.upper_arm_twist,
                lower_arm_twist: humanoid.lower_arm_twist,
                upper_leg_twist: humanoid.upper_leg_twist,
                lower_leg_twist: humanoid.lower_leg_twist,
                feet_spacing: humanoid.feet_spacing,
                has_translation_dof: humanoid.has_translation_dof,
            },
            bone_limits: legacy
                .bone_limits
                .iter()
                .map(|(bone, limit)| {
                    let limit = rk3d::BoneLimit {
                        use_default_values: limit.use_default_values,
                        min: limit.min,
                        max: limit.max,
                        center: limit.center,
                        axis_length: limit.axis_length,
                    };
                    (*bone, limit)
                })
                .collect(),
            first_person_bone: legacy
                .first_person_bone
                .and_then(|node| self.bones.node_place(node)),
            gaze_curves: rk3d::GazeCurves {
                horizontal_inner: legacy.look_at_curves.horizontal_inner.clone(),
                horizontal_outer: legacy.look_at_curves.horizontal_outer.clone(),
                vertical_down: legacy.look_at_curves.vertical_down.clone(),
                vertical_up: legacy.look_at_curves.vertical_up.clone(),
            },
            expressions: legacy
                .expressions
                .iter()
                .filter_map(|held| {
                    Some(rk3d::LegacyExpression {
                        expression: keys.get(&held.name)?.clone(),
                        group_name: held.group_name.clone(),
                        material_values: held
                            .material_values
                            .iter()
                            .filter_map(|value| {
                                Some(rk3d::LegacyMaterialValue {
                                    material: self.material_place(value.material)?,
                                    property: value.property.clone(),
                                    value: value.target_value.clone(),
                                })
                            })
                            .collect(),
                    })
                })
                .collect(),
        }
    }

    pub(super) fn add_collider(&mut self, at: usize, collider: Collider) -> ElementRef {
        let place = match &self.bones.owners[at] {
            Some(part) => Scope::Part(part.clone()),
            None => Scope::Owner(Owner::Body),
        };
        let held = match &place {
            Scope::Part(part) => match self.parts.get_mut(part) {
                Some(part) => &mut part.definition.colliders,
                None => &mut self.document.body.skeleton.colliders,
            },
            _ => &mut self.document.body.skeleton.colliders,
        };
        let key = KeyMaker::with_taken(held.iter().map(|collider| &collider.key))
            .make(collider.key.as_str(), "collider");
        held.push(Collider {
            key: key.clone(),
            ..collider
        });
        ElementRef { scope: place, key }
    }

    pub(super) fn add_swing(&mut self, bones: &[usize], swing: Swing) {
        let Some(&first) = bones.first() else {
            return;
        };
        let Some(place) = self.part_for(first) else {
            return;
        };
        let home = Scope::Part(place.clone());
        let mut joints: Vec<SwingJoint> = Vec::new();
        let mut rest: Vec<usize> = Vec::new();
        for (index, &at) in bones.iter().enumerate() {
            let hangs = std::iter::successors(Some(at), |&bone| self.bones.parent(bone))
                .any(|bone| bone == first);
            let is_repeated = bones[..index].contains(&at);
            match hangs && !is_repeated {
                true => joints.push(SwingJoint {
                    bone: self.seen(at, &home),
                    ..swing.joints[index].clone()
                }),
                false if !is_repeated => rest.push(index),
                false => {}
            }
        }
        let mut colliders: Vec<ElementRef> = Vec::new();
        for collider in &swing.colliders {
            let collider = match collider.scope == home {
                true => ElementRef::local(collider.key.clone()),
                false => collider.clone(),
            };
            if !colliders.contains(&collider) {
                colliders.push(collider);
            }
        }
        if let Some(part) = self.parts.get_mut(&place) {
            let swings = &mut part.definition.swings;
            let key = KeyMaker::with_taken(swings.iter().map(|swing| &swing.key))
                .make(swing.key.as_str(), "swing");
            swings.push(Swing {
                key,
                joints,
                colliders,
                ..swing.clone()
            });
        }
        if !rest.is_empty() {
            let bones: Vec<usize> = rest.iter().map(|&index| bones[index]).collect();
            let joints = rest
                .iter()
                .map(|&index| swing.joints[index].clone())
                .collect();
            self.add_swing(&bones, Swing { joints, ..swing });
        }
    }

    fn vrm_springs(&mut self, source: &Vrm, extended: Option<&ExtendedColliders>) {
        let held = &source.spring_bone;
        let mut places: Vec<Option<ElementRef>> = Vec::with_capacity(held.colliders.len());
        for (index, collider) in held.colliders.iter().enumerate() {
            let Some(at) = self.bones.index(collider.node) else {
                places.push(None);
                continue;
            };
            let point = |point: Vec3| self.bones.local_point(at, point);
            let length = |length: f32| self.bones.local_length(at, length);
            let plain = match collider.shape {
                vrm::ColliderShape::Sphere { offset, radius } => ColliderShape::Sphere {
                    center: point(offset),
                    radius: length(radius),
                },
                vrm::ColliderShape::Capsule {
                    offset,
                    radius,
                    tail,
                } => ColliderShape::Capsule {
                    start: point(offset),
                    end: point(tail),
                    radius: length(radius),
                },
            };
            let (shape, inside) = match extended.and_then(|extended| extended.shape_of(index)) {
                None => (plain, false),
                Some(vrm::ExtendedShape::Sphere {
                    offset,
                    radius,
                    inside,
                }) => {
                    let shape = ColliderShape::Sphere {
                        center: point(*offset),
                        radius: length(*radius),
                    };
                    (shape, *inside)
                }
                Some(vrm::ExtendedShape::Capsule {
                    offset,
                    radius,
                    tail,
                    inside,
                }) => {
                    let shape = ColliderShape::Capsule {
                        start: point(*offset),
                        end: point(*tail),
                        radius: length(*radius),
                    };
                    (shape, *inside)
                }
                Some(vrm::ExtendedShape::Plane { offset, normal }) => {
                    let shape = ColliderShape::Plane {
                        center: point(*offset),
                        normal: *normal,
                    };
                    (shape, false)
                }
            };
            let groups: Vec<String> = held
                .collider_groups
                .iter()
                .filter(|group| group.colliders.contains(&index) && !group.name.is_empty())
                .map(|group| group.name.clone())
                .collect();
            let name = self.model.node(collider.node).name.clone();
            let collider = Collider {
                key: self.bones.key(at).clone(),
                name,
                bone: match self.bones.owners[at] {
                    Some(_) => ElementRef::local(self.bones.key(at).clone()),
                    None => ElementRef::body(self.bones.key(at).clone()),
                },
                shape,
                inside,
                global: false,
                bones_as_spheres: false,
                groups,
            };
            places.push(Some(self.add_collider(at, collider)));
        }
        for (index, spring) in held.springs.iter().enumerate() {
            let known: Vec<(usize, &vrm::SpringJoint)> = spring
                .joints
                .iter()
                .filter_map(|joint| Some((self.bones.index(joint.node)?, joint)))
                .collect();
            let Some((_, first)) = known.first() else {
                continue;
            };
            let own = VrmSpring {
                stiffness: first.stiffness,
                drag: first.drag,
                gravity_power: first.gravity_power,
                gravity_direction: first.gravity_direction,
                center: spring
                    .center
                    .and_then(|center| self.bones.node_place(center)),
            };
            let radius_of =
                |at: usize, joint: &vrm::SpringJoint| self.bones.local_length(at, joint.hit_radius);
            let radius = radius_of(known[0].0, first);
            let differs = |value: f32, common: f32| (value != common).then_some(value);
            let joints = known
                .iter()
                .map(|(at, joint)| SwingJoint {
                    radius: differs(radius_of(*at, joint), radius),
                    stiffness: differs(joint.stiffness, own.stiffness),
                    drag: differs(joint.drag, own.drag),
                    gravity_power: differs(joint.gravity_power, own.gravity_power),
                    gravity_direction: (joint.gravity_direction != own.gravity_direction)
                        .then_some(joint.gravity_direction),
                    ..SwingJoint::new(ElementRef::local(self.bones.key(*at).clone()))
                })
                .collect();
            let name = match spring.name.is_empty() {
                true => self.model.node(known[0].1.node).name.clone(),
                false => spring.name.clone(),
            };
            let key = KeyMaker::new().make(&name, &format!("swing-{}", index + 1));
            let colliders = spring
                .collider_groups
                .iter()
                .filter_map(|&group| held.collider_groups.get(group))
                .flat_map(|group| &group.colliders)
                .filter_map(|&collider| places.get(collider).cloned().flatten())
                .collect();
            let bones: Vec<usize> = known.iter().map(|(at, _)| *at).collect();
            self.add_swing(
                &bones,
                Swing {
                    key,
                    name,
                    joints,
                    radius,
                    colliders,
                    vrm: Some(own),
                    physbone: None,
                },
            );
        }
    }

    pub(super) fn add_constraint(
        &mut self,
        at: usize,
        order: i32,
        stage: ConstraintStage,
        weight: f32,
        rule: impl FnOnce(&dyn Fn(usize) -> ElementRef) -> Rule,
    ) {
        let home = match &self.bones.owners[at] {
            Some(part) => Scope::Part(part.clone()),
            None => Scope::Owner(Owner::Body),
        };
        let seen = |at: usize| self.seen(at, &home);
        let constraint = Constraint {
            key: self.bones.key(at).clone(),
            bone: seen(at),
            stage,
            order,
            enabled: true,
            weight,
            rule: rule(&seen),
        };
        let held = match &home {
            Scope::Part(part) => match self.parts.get_mut(part) {
                Some(part) => &mut part.definition.constraints,
                None => return,
            },
            _ => &mut self.document.body.skeleton.constraints,
        };
        let key = KeyMaker::with_taken(held.iter().map(|held| &held.key))
            .make(constraint.key.as_str(), "constraint");
        held.push(Constraint { key, ..constraint });
    }

    fn vrm_constraints(&mut self, source: &Vrm) {
        for (order, held) in source.constraints.iter().enumerate() {
            let (Some(at), Some(from)) = (
                self.bones.index(held.node),
                self.bones.index(held.constraint.source()),
            ) else {
                continue;
            };
            let rest = |at: usize| -> Quat {
                let bone: Bone = self.bones.bone(self.model, at);
                bone.rotation
            };
            let at_rest = rest(at);
            let offset = (rest(from).inverse() * at_rest).normalize();
            let only = |bone: ElementRef| vec![ConstraintSource { bone, weight: 1.0 }];
            self.add_constraint(
                at,
                order as i32,
                ConstraintStage::BeforePhysics,
                held.constraint.weight(),
                |seen| match held.constraint {
                    vrm::Constraint::Roll { axis, .. } => Rule::Roll {
                        source: seen(from),
                        axis: axis.direction(),
                    },
                    vrm::Constraint::Aim { axis, .. } => Rule::Aim {
                        sources: only(seen(from)),
                        axes: Axes::ALL,
                        aim_axis: axis.direction(),
                        up_axis: Vec3::Y,
                        world_up: WorldUp::None,
                        at_rest,
                        offset: Quat::IDENTITY,
                        local: false,
                        freeze_to_world: false,
                    },
                    vrm::Constraint::Rotation { .. } => Rule::Rotation {
                        sources: only(seen(from)),
                        axes: Axes::ALL,
                        at_rest,
                        offset,
                        local: true,
                        freeze_to_world: false,
                    },
                },
            );
        }
    }
}
