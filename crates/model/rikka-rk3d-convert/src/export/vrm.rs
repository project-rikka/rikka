use std::collections::BTreeMap;

use glam::{Quat, Vec3, Vec4};
use rikka_model_core::{Humanoid, NodeId};
use rikka_rk3d::{
    Collider, ColliderShape, Constraint, ElementRef, Expression, FirstPerson, Key, LegacyUser,
    LegacyVrm, LookAt, LookAtKind, LookRange, MaterialOperation, MaterialProperty, Owner, PartRef,
    Role, Rule, Scope, Suppression, Swing, Viseme, VrmMeta, VrmTarget,
};
use rikka_vrm as vrm;
use rustc_hash::FxHashMap;

use super::spring::spring_from_physbone;
use super::{Purpose, Scene};
use crate::displayed::{to_displayed, to_linear};

const STRAIGHT: f32 = 0.999;

impl Scene<'_> {
    pub(super) fn add_vrm(&mut self) {
        let is_character = self.document.info.kind == rikka_rk3d::ModelKind::Character;
        let humanoid = self.humanoid();
        let has_springs = self
            .document
            .parts()
            .any(|(_, part)| !part.definition.swings.is_empty());
        if self.purpose == Purpose::Engine {
            self.report_engine_losses();
        }
        let target = self.document.targets.vrm.as_ref();
        if self.purpose == Purpose::View
            && !is_character
            && humanoid.is_empty()
            && self.document.body.expressions.is_empty()
            && !has_springs
        {
            return;
        }
        let default = VrmTarget::default();
        let target = target.unwrap_or(&default);
        let look_at = target.look_at.unwrap_or_else(default_look_at);
        let extension = vrm::Vrm {
            version: match target.legacy.is_some() {
                true => vrm::VrmVersion::Legacy,
                false => vrm::VrmVersion::V1,
            },
            meta: self.meta(&target.meta),
            humanoid,
            first_person: self.first_person(target),
            look_at: vrm::LookAt {
                offset_from_head: look_at.offset_from_head,
                kind: match look_at.kind {
                    LookAtKind::Bone => vrm::LookAtKind::Bone,
                    LookAtKind::Expression => vrm::LookAtKind::Expression,
                },
                horizontal_inner: range_of(look_at.horizontal_inner),
                horizontal_outer: range_of(look_at.horizontal_outer),
                vertical_down: range_of(look_at.vertical_down),
                vertical_up: range_of(look_at.vertical_up),
            },
            expressions: self.vrm_expressions(),
            spring_bone: vrm::SpringBone::default(),
            constraints: self.vrm_constraints(),
        };
        let (spring_bone, extended) = self.springs();
        self.builder.extend_with(vrm::Vrm {
            spring_bone,
            ..extension
        });
        if !extended.is_empty() {
            self.builder.extend_with(extended);
        }
        if let Some(legacy) = &target.legacy {
            let legacy = self.legacy(legacy);
            self.builder.extend_with(legacy);
        }
    }

    fn report_engine_losses(&mut self) {
        let parts: Vec<_> = self
            .resolved
            .parts
            .keys()
            .filter_map(|place| self.document.part(place))
            .collect();
        let swings = parts.iter().any(|part| !part.definition.swings.is_empty());
        let constraints = parts
            .iter()
            .any(|part| !part.definition.constraints.is_empty())
            || !self.document.body.skeleton.constraints.is_empty();
        let moves_more = |expression: &Expression| {
            !expression.materials.is_empty()
                || !expression.textures.is_empty()
                || !expression.bones.is_empty()
        };
        if self.document.body.expressions.iter().any(moves_more) {
            self.lose("expressions keep only what they do to the shape");
        }
        if swings {
            self.lose("swinging parts are not kept");
        }
        if constraints {
            self.lose("constraints are not kept");
        }
    }

    pub(super) fn humanoid(&self) -> Humanoid {
        let mut humanoid = Humanoid::default();
        for index in 0..self.rig.len() {
            if let Some(human) = self.rig.bone(index).human {
                humanoid.set_bone(human, Some(self.bones[index]));
            }
        }
        humanoid
    }

    fn meta(&self, meta: &VrmMeta) -> vrm::Meta {
        let info = &self.document.info;
        vrm::Meta {
            name: info.name.clone(),
            version: meta.version.clone(),
            authors: info.authors.clone(),
            copyright: meta.copyright.clone(),
            contact: meta.contact.clone(),
            references: meta.references.clone(),
            third_party_licenses: meta.third_party_licenses.clone(),
            thumbnail: self.thumbnail,
            license_url: meta.license_url.clone(),
            other_license_url: meta.other_license_url.clone(),
            avatar_permission: match meta.avatar_permission {
                rikka_rk3d::AvatarPermission::OnlyAuthor => vrm::AvatarPermission::OnlyAuthor,
                rikka_rk3d::AvatarPermission::OnlySeparatelyLicensedPerson => {
                    vrm::AvatarPermission::OnlySeparatelyLicensedPerson
                }
                rikka_rk3d::AvatarPermission::Everyone => vrm::AvatarPermission::Everyone,
            },
            commercial_usage: match meta.commercial_usage {
                rikka_rk3d::CommercialUsage::PersonalNonProfit => {
                    vrm::CommercialUsage::PersonalNonProfit
                }
                rikka_rk3d::CommercialUsage::PersonalProfit => vrm::CommercialUsage::PersonalProfit,
                rikka_rk3d::CommercialUsage::Corporation => vrm::CommercialUsage::Corporation,
            },
            credit_notation: match meta.credit_notation {
                rikka_rk3d::CreditNotation::Required => vrm::CreditNotation::Required,
                rikka_rk3d::CreditNotation::Unnecessary => vrm::CreditNotation::Unnecessary,
            },
            modification: match meta.modification {
                rikka_rk3d::Modification::Prohibited => vrm::Modification::Prohibited,
                rikka_rk3d::Modification::AllowModification => vrm::Modification::AllowModification,
                rikka_rk3d::Modification::AllowModificationRedistribution => {
                    vrm::Modification::AllowModificationRedistribution
                }
            },
            allow_redistribution: meta.allow_redistribution,
            allow_excessively_violent_usage: meta.allow_excessively_violent_usage,
            allow_excessively_sexual_usage: meta.allow_excessively_sexual_usage,
            allow_political_or_religious_usage: meta.allow_political_or_religious_usage,
            allow_antisocial_or_hate_usage: meta.allow_antisocial_or_hate_usage,
        }
    }

    fn first_person(&self, target: &VrmTarget) -> Vec<vrm::MeshAnnotation> {
        target
            .first_person
            .iter()
            .filter_map(|(part, kind)| {
                Some(vrm::MeshAnnotation {
                    node: self.shown.get(part)?.node,
                    kind: match kind {
                        FirstPerson::Auto => vrm::FirstPersonKind::Auto,
                        FirstPerson::Both => vrm::FirstPersonKind::Both,
                        FirstPerson::ThirdPersonOnly => vrm::FirstPersonKind::ThirdPersonOnly,
                        FirstPerson::FirstPersonOnly => vrm::FirstPersonKind::FirstPersonOnly,
                    },
                })
            })
            .collect()
    }

    fn vrm_expressions(&mut self) -> Vec<vrm::Expression> {
        let document = self.document;
        let expressions = &document.body.expressions;
        let names = expression_names(expressions);
        let mut result = Vec::with_capacity(expressions.len());
        for expression in expressions {
            let mut described = vrm::Expression::new(names[&expression.key].clone());
            described.is_binary = expression.binary;
            described.override_blink = override_of(expression.blink);
            described.override_look_at = override_of(expression.look_at);
            described.override_mouth = override_of(expression.mouth);
            for (held, weight) in included(expressions, expression) {
                self.bind(&mut described, held, weight);
            }
            result.push(described);
        }
        result
    }

    fn bind(&mut self, described: &mut vrm::Expression, held: &Expression, weight: f32) {
        let home = Scope::Owner(Owner::Body);
        for bind in &held.morphs {
            let morph = bind.morph.resolved(&home);
            let Scope::Part(part) = &morph.scope else {
                continue;
            };
            let place = self
                .shown
                .get(part)
                .and_then(|shown| Some((shown.node, *shown.morphs.get(&morph.key)?)));
            if let Some((node, index)) = place {
                let weight = weight * bind.weight;
                match described
                    .morph_binds
                    .iter_mut()
                    .find(|held| (held.node, held.index) == (node, index))
                {
                    Some(held) => held.weight += weight,
                    None => described.morph_binds.push(vrm::MorphBind {
                        node,
                        index,
                        weight,
                    }),
                }
            }
        }
        for bind in &held.materials {
            let color = color_of(bind.property);
            let targets = match &bind.material {
                Some(material) => vec![material.resolved(&home)],
                None => self.materials.keys().cloned().collect(),
            };
            for material in targets {
                let (Some(&id), Some(color)) = (self.materials.get(&material), color) else {
                    if color.is_none() {
                        self.lose(format!(
                            "expression \"{}\" moves a value VRM lacks",
                            held.name
                        ));
                    }
                    continue;
                };
                let value = |at: usize| bind.value.get(at).copied().unwrap_or(1.0);
                let target = Vec4::new(value(0), value(1), value(2), value(3));
                let base = color_value(self.builder.model().material(id), color);
                let end = match bind.operation {
                    MaterialOperation::Target => target,
                    MaterialOperation::Multiply => to_linear(to_displayed(base) * target),
                    MaterialOperation::Add => to_linear(to_displayed(base) + target),
                };
                described.material_color_binds.push(vrm::MaterialColorBind {
                    material: id,
                    color,
                    value: base.lerp(end, weight),
                });
            }
        }
        for bind in &held.textures {
            if let Some(&material) = self.materials.get(&bind.material.resolved(&home)) {
                described
                    .texture_transform_binds
                    .push(vrm::TextureTransformBind {
                        material,
                        scale: bind.scale,
                        offset: bind.offset,
                    });
            }
        }
        if !held.bones.is_empty() {
            self.lose(format!(
                "expression \"{}\" moves bones, which VRM cannot",
                held.name
            ));
        }
        if held.mmd.is_some() {
            self.lose(format!(
                "expression \"{}\" has parts only MMD knows",
                held.name
            ));
        }
    }

    pub(super) fn constraints(&self) -> Vec<(Scope, Constraint)> {
        let body = Scope::Owner(Owner::Body);
        let mut all: Vec<(Scope, Constraint)> = self
            .document
            .body
            .skeleton
            .constraints
            .iter()
            .map(|constraint| (body.clone(), constraint.clone()))
            .collect();
        for place in self.resolved.parts.keys() {
            if let Some(part) = self.document.part(place) {
                let home = Scope::Part(place.clone());
                let constraints = &part.definition.constraints;
                all.extend(constraints.iter().map(|held| (home.clone(), held.clone())));
            }
        }
        all.retain(|(_, constraint)| constraint.enabled && constraint.weight > 0.0);
        all.sort_by_key(|(_, constraint)| (constraint.stage, constraint.order));
        all
    }

    fn vrm_constraints(&mut self) -> Vec<vrm::NodeConstraint> {
        let mut result = Vec::new();
        for (home, constraint) in self.constraints() {
            let Some(node) = self.bone(&constraint.bone.resolved(&home)) else {
                continue;
            };
            let described = self.vrm_constraint(&home, &constraint);
            match described {
                Some(constraint) => result.push(vrm::NodeConstraint { node, constraint }),
                None => self.lose(format!(
                    "constraint \"{}\" has no counterpart in VRM",
                    constraint.key
                )),
            }
        }
        result
    }

    fn vrm_constraint(&self, home: &Scope, constraint: &Constraint) -> Option<vrm::Constraint> {
        let source = |bone: &ElementRef| self.bone(&bone.resolved(home));
        let weight = constraint.weight;
        match &constraint.rule {
            Rule::Roll { source: bone, axis } => Some(vrm::Constraint::Roll {
                source: source(bone)?,
                axis: roll_axis(*axis)?,
                weight,
            }),
            Rule::Aim {
                sources, aim_axis, ..
            } => {
                let [only] = &sources[..] else {
                    return None;
                };
                Some(vrm::Constraint::Aim {
                    source: source(&only.bone)?,
                    axis: aim_axis_of(*aim_axis)?,
                    weight,
                })
            }
            Rule::Rotation {
                sources,
                axes,
                offset,
                ..
            } => {
                let [only] = &sources[..] else {
                    return None;
                };
                let is_plain = *axes == rikka_rk3d::Axes::ALL && offset.is_near_identity();
                is_plain.then_some(vrm::Constraint::Rotation {
                    source: source(&only.bone)?,
                    weight,
                })
            }
            Rule::Grant {
                source: bone,
                ratio,
                rotation: true,
                translation: false,
                ..
            } if (0.0..=1.0).contains(ratio) => Some(vrm::Constraint::Rotation {
                source: source(bone)?,
                weight: weight * ratio,
            }),
            _ => None,
        }
    }

    fn springs(&mut self) -> (vrm::SpringBone, vrm::ExtendedColliders) {
        let mut result = vrm::SpringBone::default();
        let mut extended = vrm::ExtendedColliders::default();
        let mut placed: FxHashMap<ElementRef, usize> = FxHashMap::default();
        let mut groups: BTreeMap<(String, Vec<usize>), usize> = BTreeMap::new();
        let document = self.document;
        for place in self
            .resolved
            .parts
            .keys()
            .cloned()
            .collect::<Vec<PartRef>>()
        {
            let Some(part) = document.part(&place) else {
                continue;
            };
            let home = Scope::Part(place);
            for swing in &part.definition.swings {
                let mut named: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for collider in &swing.colliders {
                    let collider = collider.resolved(&home);
                    let index = match placed.get(&collider) {
                        Some(&index) => index,
                        None => {
                            let Some((scope, held)) = find_collider(document, &collider) else {
                                continue;
                            };
                            let Some(node) = self.bone(&held.bone.resolved(&scope)) else {
                                continue;
                            };
                            let index = result.colliders.len();
                            let turn = self.axes_of(&held.bone.resolved(&scope));
                            result.colliders.push(add_collider(
                                held,
                                node,
                                turn,
                                index,
                                &mut extended,
                            ));
                            placed.insert(collider.clone(), index);
                            index
                        }
                    };
                    let name = find_collider(document, &collider)
                        .and_then(|(_, held)| held.groups.first().cloned())
                        .unwrap_or_default();
                    named.entry(name).or_default().push(index);
                }
                let collider_groups = named
                    .into_iter()
                    .map(|(name, colliders)| {
                        *groups
                            .entry((name.clone(), colliders.clone()))
                            .or_insert_with(|| {
                                result
                                    .collider_groups
                                    .push(vrm::ColliderGroup { name, colliders });
                                result.collider_groups.len() - 1
                            })
                    })
                    .collect::<Vec<_>>();
                for spring in self.chains(&home, swing) {
                    result.springs.push(vrm::Spring {
                        collider_groups: collider_groups.clone(),
                        ..spring
                    });
                }
            }
        }
        (result, extended)
    }

    fn axes_of(&self, bone: &ElementRef) -> Quat {
        self.rig
            .index(bone)
            .map_or(Quat::IDENTITY, |index| self.rig.axes(index))
    }

    fn chains(&mut self, home: &Scope, swing: &Swing) -> Vec<vrm::Spring> {
        let own = match (&swing.vrm, &swing.physbone) {
            (Some(spring), _) => spring.clone(),
            (None, Some(physbone)) => {
                self.lose(format!(
                    "\"{}\" swings only about as its PhysBone",
                    swing.name
                ));
                spring_from_physbone(physbone)
            }
            (None, None) => rikka_rk3d::VrmSpring::default(),
        };
        let joints: Vec<(usize, vrm::SpringJoint)> = swing
            .joints
            .iter()
            .filter_map(|joint| {
                let index = self.rig.index(&joint.bone.resolved(home))?;
                let described = vrm::SpringJoint {
                    node: self.bones[index],
                    hit_radius: joint.radius.unwrap_or(swing.radius),
                    stiffness: joint.stiffness.unwrap_or(own.stiffness),
                    gravity_power: joint.gravity_power.unwrap_or(own.gravity_power),
                    gravity_direction: joint.gravity_direction.unwrap_or(own.gravity_direction),
                    drag: joint.drag.unwrap_or(own.drag),
                };
                Some((index, described))
            })
            .collect();
        let center = own
            .center
            .as_ref()
            .and_then(|center| self.bone(&center.resolved(home)));
        let above = |index: usize| {
            std::iter::successors(self.rig.parent(index), |&bone| self.rig.parent(bone))
                .find_map(|bone| joints.iter().position(|(held, _)| *held == bone))
        };
        let parents: Vec<Option<usize>> = joints.iter().map(|(index, _)| above(*index)).collect();
        let is_forked =
            |at: usize| parents.iter().filter(|parent| **parent == Some(at)).count() > 1;
        let mut chains: Vec<Vec<usize>> = Vec::new();
        for (at, parent) in parents.iter().enumerate() {
            let continued = parent
                .filter(|&parent| !is_forked(parent))
                .and_then(|parent| {
                    chains
                        .iter()
                        .position(|chain| chain.last() == Some(&parent))
                });
            match continued {
                Some(chain) => chains[chain].push(at),
                None => chains.push(vec![at]),
            }
        }
        chains
            .into_iter()
            .map(|chain| vrm::Spring {
                name: swing.name.clone(),
                joints: chain.into_iter().map(|at| joints[at].1).collect(),
                collider_groups: Vec::new(),
                center,
            })
            .collect()
    }

    fn legacy(&self, legacy: &LegacyVrm) -> vrm::VrmLegacy {
        let home = Scope::Owner(Owner::Body);
        let muscles = &legacy.muscles;
        let names = expression_names(&self.document.body.expressions);
        vrm::VrmLegacy {
            license: vrm::LegacyLicense {
                allowed_user: match legacy.allowed_user {
                    LegacyUser::OnlyAuthor => vrm::LegacyUser::OnlyAuthor,
                    LegacyUser::ExplicitlyLicensedPerson => {
                        vrm::LegacyUser::ExplicitlyLicensedPerson
                    }
                    LegacyUser::Everyone => vrm::LegacyUser::Everyone,
                },
                violent_usage: legacy.violent_usage,
                sexual_usage: legacy.sexual_usage,
                commercial_usage: legacy.commercial_usage,
                other_permission_url: legacy.other_permission_url.clone(),
                license: vrm::LicenseName::from_name(&legacy.license).unwrap_or_default(),
                other_license_url: legacy.other_license_url.clone(),
            },
            humanoid: vrm::LegacyHumanoid {
                arm_stretch: muscles.arm_stretch,
                leg_stretch: muscles.leg_stretch,
                upper_arm_twist: muscles.upper_arm_twist,
                lower_arm_twist: muscles.lower_arm_twist,
                upper_leg_twist: muscles.upper_leg_twist,
                lower_leg_twist: muscles.lower_leg_twist,
                feet_spacing: muscles.feet_spacing,
                has_translation_dof: muscles.has_translation_dof,
            },
            bone_limits: legacy
                .bone_limits
                .iter()
                .map(|(bone, limit)| {
                    let limit = vrm::BoneLimit {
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
                .as_ref()
                .and_then(|bone| self.bone(&bone.resolved(&home))),
            look_at_curves: vrm::LookAtCurves {
                horizontal_inner: legacy.gaze_curves.horizontal_inner.clone(),
                horizontal_outer: legacy.gaze_curves.horizontal_outer.clone(),
                vertical_down: legacy.gaze_curves.vertical_down.clone(),
                vertical_up: legacy.gaze_curves.vertical_up.clone(),
            },
            expressions: legacy
                .expressions
                .iter()
                .filter_map(|held| {
                    let name = names.get(&held.expression)?.clone();
                    Some(vrm::LegacyExpression {
                        name,
                        group_name: held.group_name.clone(),
                        material_values: held
                            .material_values
                            .iter()
                            .filter_map(|value| {
                                let material = value.material.resolved(&home);
                                Some(vrm::LegacyMaterialValue {
                                    material: *self.materials.get(&material)?,
                                    property: value.property.clone(),
                                    target_value: value.value.clone(),
                                })
                            })
                            .collect(),
                    })
                })
                .collect(),
        }
    }
}

fn default_look_at() -> LookAt {
    let vrm::LookAt {
        offset_from_head,
        horizontal_inner,
        ..
    } = vrm::LookAt::default();
    let range = LookRange {
        input_max_degrees: horizontal_inner.input_max_degrees,
        output_scale: horizontal_inner.output_scale,
    };
    LookAt {
        kind: LookAtKind::Bone,
        offset_from_head,
        horizontal_inner: range,
        horizontal_outer: range,
        vertical_down: range,
        vertical_up: range,
    }
}

fn range_of(range: LookRange) -> vrm::RangeMap {
    vrm::RangeMap::new(range.input_max_degrees, range.output_scale)
}

fn override_of(suppression: Suppression) -> vrm::ExpressionOverride {
    match suppression {
        Suppression::None => vrm::ExpressionOverride::None,
        Suppression::Block => vrm::ExpressionOverride::Block,
        Suppression::Blend => vrm::ExpressionOverride::Blend,
    }
}

fn expression_names(expressions: &[Expression]) -> FxHashMap<Key, vrm::ExpressionName> {
    let preset_of = |expression: &Expression, by_viseme: bool| {
        expression.roles.iter().find_map(|role| match role {
            Role::Vrm { preset } if !by_viseme => vrm::ExpressionPreset::from_name(preset),
            Role::Viseme { sound } if by_viseme => match sound {
                Viseme::Aa => Some(vrm::ExpressionPreset::Aa),
                Viseme::Ih => Some(vrm::ExpressionPreset::Ih),
                Viseme::Ou => Some(vrm::ExpressionPreset::Ou),
                Viseme::E => Some(vrm::ExpressionPreset::Ee),
                Viseme::Oh => Some(vrm::ExpressionPreset::Oh),
                _ => None,
            },
            _ => None,
        })
    };
    let mut names: FxHashMap<Key, vrm::ExpressionName> = FxHashMap::default();
    for by_viseme in [false, true] {
        for expression in expressions {
            if names.contains_key(&expression.key) {
                continue;
            }
            if let Some(preset) = preset_of(expression, by_viseme)
                && !names.values().any(|name| name.preset() == Some(preset))
            {
                names.insert(expression.key.clone(), preset.into());
            }
        }
    }
    for expression in expressions {
        let taken = |name: &str, names: &FxHashMap<Key, vrm::ExpressionName>| {
            names.values().any(|held| held.as_str() == name)
        };
        if !names.contains_key(&expression.key) {
            let name = match expression.name.is_empty() || taken(&expression.name, &names) {
                true => expression.key.to_string(),
                false => expression.name.clone(),
            };
            names.insert(expression.key.clone(), vrm::ExpressionName::Custom(name));
        }
    }
    names
}

pub(super) fn included<'e>(
    expressions: &'e [Expression],
    whole: &'e Expression,
) -> Vec<(&'e Expression, f32)> {
    let mut found = Vec::new();
    let mut waiting = vec![(whole, 1.0, 0)];
    while let Some((expression, weight, depth)) = waiting.pop() {
        found.push((expression, weight));
        if depth > expressions.len() {
            break;
        }
        for bind in &expression.expressions {
            if let Some(held) = expressions.iter().find(|held| held.key == bind.expression) {
                waiting.push((held, weight * bind.weight, depth + 1));
            }
        }
    }
    found
}

fn color_of(property: MaterialProperty) -> Option<vrm::MaterialColor> {
    Some(match property {
        MaterialProperty::BaseColor => vrm::MaterialColor::Base,
        MaterialProperty::EmissiveColor => vrm::MaterialColor::Emissive,
        MaterialProperty::ShadeColor => vrm::MaterialColor::Shade,
        MaterialProperty::MatcapColor => vrm::MaterialColor::Matcap,
        MaterialProperty::RimColor => vrm::MaterialColor::Rim,
        MaterialProperty::OutlineColor => vrm::MaterialColor::Outline,
        _ => return None,
    })
}

fn color_value(material: &rikka_model_core::Material, color: vrm::MaterialColor) -> Vec4 {
    let toon = |pick: fn(&rikka_model_core::Toon) -> Vec3| match &material.shading {
        rikka_model_core::Shading::Toon(toon) => pick(toon).extend(1.0),
        rikka_model_core::Shading::Pbr(_) | rikka_model_core::Shading::Unlit(_) => Vec4::ONE,
    };
    match color {
        vrm::MaterialColor::Base => material.base_color,
        vrm::MaterialColor::Emissive => material.emissive.extend(1.0),
        vrm::MaterialColor::Shade => toon(|toon| toon.shade_color),
        vrm::MaterialColor::Matcap => toon(|toon| toon.matcap_color),
        vrm::MaterialColor::Rim => toon(|toon| toon.rim_color),
        vrm::MaterialColor::Outline => toon(|toon| toon.outline.color),
    }
}

fn roll_axis(axis: Vec3) -> Option<vrm::RollAxis> {
    [vrm::RollAxis::X, vrm::RollAxis::Y, vrm::RollAxis::Z]
        .into_iter()
        .find(|known| known.direction().dot(axis).abs() > STRAIGHT)
}

fn aim_axis_of(axis: Vec3) -> Option<vrm::AimAxis> {
    [
        vrm::AimAxis::PositiveX,
        vrm::AimAxis::NegativeX,
        vrm::AimAxis::PositiveY,
        vrm::AimAxis::NegativeY,
        vrm::AimAxis::PositiveZ,
        vrm::AimAxis::NegativeZ,
    ]
    .into_iter()
    .find(|known| known.direction().dot(axis.normalize_or_zero()) > STRAIGHT)
}

pub(crate) fn find_collider<'d>(
    document: &'d rikka_rk3d::Document,
    place: &ElementRef,
) -> Option<(Scope, &'d Collider)> {
    let held = match &place.scope {
        Scope::Owner(Owner::Body) => &document.body.skeleton.colliders,
        Scope::Part(part) => &document.part(part)?.definition.colliders,
        _ => return None,
    };
    let collider = held.iter().find(|collider| collider.key == place.key)?;
    Some((place.scope.clone(), collider))
}

fn add_collider(
    collider: &Collider,
    node: NodeId,
    turn: Quat,
    index: usize,
    extended: &mut vrm::ExtendedColliders,
) -> vrm::Collider {
    let inside = collider.inside;
    let plain = match collider.shape {
        ColliderShape::Sphere { center, radius } => vrm::ExtendedShape::Sphere {
            offset: turn * center,
            radius,
            inside,
        },
        ColliderShape::Capsule { start, end, radius } => vrm::ExtendedShape::Capsule {
            offset: turn * start,
            tail: turn * end,
            radius,
            inside,
        },
        ColliderShape::Plane { center, normal } => vrm::ExtendedShape::Plane {
            offset: turn * center,
            normal: turn * normal,
        },
    };
    if inside || matches!(collider.shape, ColliderShape::Plane { .. }) {
        extended.colliders.push(vrm::ExtendedCollider {
            collider: index,
            shape: plain,
        });
    }
    vrm::Collider {
        node,
        shape: plain.fallback(),
    }
}
