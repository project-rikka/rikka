use std::collections::BTreeSet;

use glam::{Quat, Vec3};
use rikka_mmd::{
    Pmx, PmxAeroModel, PmxBlend, PmxBoneFlags, PmxDisplayTarget, PmxJointKind, PmxLimits,
    PmxMaterialOffset, PmxOffsets, PmxPanel, PmxPhysics, PmxShape, PmxSoftBody, PmxSoftBodyFlags,
    PmxSoftBodyShape, PmxTail,
};
use rikka_model_core::MaterialId;
use rikka_rk3d::{
    BoneBind, ConstraintStage, DisplayFrame, DisplayItem, ElementRef, Expression, ExpressionBind,
    IkLimits, IkLink, Impulse, Key, KeyMaker, MaterialBind, MaterialOperation, MaterialProperty,
    MmdAeroModel, MmdAnchor, MmdBody, MmdBodyShape, MmdBone, MmdClusterConfig, MmdDynamics,
    MmdExpression, MmdJoint, MmdJointKind, MmdMaterialSlot, MmdPanel, MmdPart, MmdRange,
    MmdSoftBody, MmdSoftBodyConfig, MmdSoftBodyShape, MmdSolverSteps, MmdStiffness, MmdTail,
    MmdTarget, MorphCategory, Names, PartRef, Role, Rule, Scope,
};

use rustc_hash::FxHashMap;

use super::Reading;
use crate::export::ENGLISH;

impl Reading<'_> {
    pub(super) fn read_pmx(&mut self) {
        let model = self.model;
        let Some(source) = model.extensions.get::<Pmx>() else {
            return;
        };
        let bodies = self.pmx_physics(source);
        let keys: Vec<Key> = source
            .morphs
            .iter()
            .enumerate()
            .map(|(index, morph)| {
                self.expressions
                    .make(&morph.name, &format!("expression-{}", index + 1))
            })
            .collect();
        self.pmx_expressions(source, &keys, &bodies);
        self.pmx_constraints(source);
        let bones = source
            .bones
            .iter()
            .filter_map(|bone| {
                let has = |flag| bone.flags.has(flag);
                Some(MmdBone {
                    bone: self.bones.node_place(bone.node)?,
                    layer: bone.layer,
                    rotatable: has(PmxBoneFlags::ROTATABLE),
                    translatable: has(PmxBoneFlags::TRANSLATABLE),
                    visible: has(PmxBoneFlags::VISIBLE),
                    operable: has(PmxBoneFlags::OPERABLE),
                    after_physics: has(PmxBoneFlags::PHYSICS_AFTER),
                    tail: match bone.tail {
                        PmxTail::Offset(offset) => MmdTail::Offset { offset },
                        PmxTail::Bone(tail) => tail
                            .and_then(|tail| self.bones.node_place(source.bones.get(tail)?.node))
                            .map_or(MmdTail::None, |bone| MmdTail::Bone { bone }),
                    },
                    fixed_axis: bone.fixed_axis,
                    local_axes: bone.local_axes.map(|(x, z)| [x, z]),
                    external_parent: bone.external_parent,
                })
            })
            .collect();
        let frames = source
            .display_frames
            .iter()
            .map(|frame| DisplayFrame {
                name: frame.name.clone(),
                english_name: frame.english_name.clone(),
                special: frame.special,
                items: frame
                    .targets
                    .iter()
                    .filter_map(|target| match *target {
                        PmxDisplayTarget::Bone(bone) => {
                            let bone = self.bones.node_place(source.bones.get(bone)?.node)?;
                            Some(DisplayItem::Bone { bone })
                        }
                        PmxDisplayTarget::Morph(morph) => Some(DisplayItem::Expression {
                            expression: keys.get(morph)?.clone(),
                        }),
                    })
                    .collect(),
            })
            .collect();
        self.document.targets.mmd = Some(MmdTarget {
            english_name: source.english_name.clone(),
            comment: source.comment.clone(),
            english_comment: source.english_comment.clone(),
            bones,
            frames,
            materials: self.drawn_materials(source.materials.len()),
        });
    }

    fn drawn_materials(&self, count: usize) -> Vec<MmdMaterialSlot> {
        (0..count as u32)
            .filter_map(|index| {
                let place = self.materials.get(&MaterialId(index))?;
                self.parts.iter().find_map(|(part, held)| {
                    held.definition
                        .materials
                        .iter()
                        .find(|slot| slot.material == *place)
                        .map(|slot| MmdMaterialSlot {
                            part: part.clone(),
                            material: slot.key.clone(),
                        })
                })
            })
            .collect()
    }

    fn pmx_expressions(&mut self, source: &Pmx, keys: &[Key], bodies: &[Option<ElementRef>]) {
        let group = |offsets: &[rikka_mmd::PmxGroupOffset]| -> Vec<ExpressionBind> {
            offsets
                .iter()
                .filter_map(|offset| {
                    Some(ExpressionBind {
                        expression: keys.get(offset.morph)?.clone(),
                        weight: offset.ratio,
                    })
                })
                .collect()
        };
        for (index, morph) in source.morphs.iter().enumerate() {
            let panel = match morph.panel {
                PmxPanel::Hidden => MmdPanel::Hidden,
                PmxPanel::Eyebrow => MmdPanel::Eyebrow,
                PmxPanel::Eye => MmdPanel::Eye,
                PmxPanel::Mouth => MmdPanel::Mouth,
                PmxPanel::Other => MmdPanel::Other,
            };
            let mut expression = Expression {
                roles: vec![Role::Mmd { panel }],
                ..Expression::new(keys[index].clone(), morph.name.clone())
            };
            if !morph.english_name.is_empty() {
                let english = Key::new(ENGLISH).expect("the name is a key");
                expression.names = Names::from([(english, morph.english_name.clone())]);
            }
            match &morph.offsets {
                PmxOffsets::Vertex | PmxOffsets::Uv { channel: 0, .. } => {
                    expression.morphs = self.morph_binds(source.root, index as u32, 1.0);
                }
                PmxOffsets::Uv { .. } => self.lose(format!(
                    "morph \"{}\" moves a further UV set, which is not kept",
                    morph.name
                )),
                PmxOffsets::Group(offsets) => expression.expressions = group(offsets),
                PmxOffsets::Flip(offsets) => {
                    expression.mmd = Some(MmdExpression {
                        flips: group(offsets),
                        impulses: Vec::new(),
                    });
                }
                PmxOffsets::Bone(offsets) => {
                    expression.bones = offsets
                        .iter()
                        .filter_map(|offset| {
                            Some(BoneBind {
                                bone: self.bones.node_place(source.bones.get(offset.bone)?.node)?,
                                translation: offset.translation,
                                rotation: unit(offset.rotation),
                            })
                        })
                        .collect();
                }
                PmxOffsets::Material(offsets) => {
                    expression.materials = offsets
                        .iter()
                        .flat_map(|offset| self.painted(offset))
                        .collect();
                }
                PmxOffsets::Impulse(offsets) => {
                    let impulses = offsets
                        .iter()
                        .filter_map(|offset| {
                            Some(Impulse {
                                body: bodies.get(offset.body).cloned().flatten()?,
                                local: offset.local,
                                velocity: offset.velocity,
                                torque: offset.torque,
                            })
                        })
                        .collect();
                    expression.mmd = Some(MmdExpression {
                        flips: Vec::new(),
                        impulses,
                    });
                }
            }
            let category = match morph.panel {
                PmxPanel::Eyebrow => MorphCategory::Eyebrow,
                PmxPanel::Eye => MorphCategory::Eye,
                PmxPanel::Mouth => MorphCategory::Mouth,
                PmxPanel::Other | PmxPanel::Hidden => MorphCategory::Other,
            };
            for place in self
                .morphs
                .get(&(source.root, index as u32))
                .cloned()
                .unwrap_or_default()
            {
                if let Some(part) = self.parts.get_mut(&place.part)
                    && let Some(held) = part
                        .mesh
                        .morphs
                        .iter_mut()
                        .find(|held| held.key == place.morph)
                {
                    held.category = category;
                }
            }
            self.document.body.expressions.push(expression);
        }
    }

    fn painted(&self, offset: &PmxMaterialOffset) -> Vec<MaterialBind> {
        let material = match offset.material {
            Some(index) => match self.material_place(MaterialId(index as u32)) {
                Some(place) => Some(place),
                None => return Vec::new(),
            },
            None => None,
        };
        let (operation, neutral) = match offset.blend {
            PmxBlend::Multiply => (MaterialOperation::Multiply, 1.0),
            PmxBlend::Add => (MaterialOperation::Add, 0.0),
        };
        let values: [(MaterialProperty, Vec<f32>); 9] = [
            (
                MaterialProperty::BaseColor,
                offset.diffuse.to_array().into(),
            ),
            (
                MaterialProperty::SpecularColor,
                offset.specular.to_array().into(),
            ),
            (MaterialProperty::SpecularPower, vec![offset.specular_power]),
            (
                MaterialProperty::AmbientColor,
                offset.ambient.to_array().into(),
            ),
            (
                MaterialProperty::OutlineColor,
                offset.edge_color.to_array().into(),
            ),
            (MaterialProperty::OutlineWidth, vec![offset.edge_size]),
            (
                MaterialProperty::TextureTint,
                offset.texture_tint.to_array().into(),
            ),
            (
                MaterialProperty::SphereTint,
                offset.sphere_tint.to_array().into(),
            ),
            (
                MaterialProperty::ToonTint,
                offset.toon_tint.to_array().into(),
            ),
        ];
        values
            .into_iter()
            .filter(|(_, value)| value.iter().any(|value| *value != neutral))
            .map(|(property, value)| MaterialBind {
                material: material.clone(),
                property,
                operation,
                value,
            })
            .collect()
    }

    fn pmx_constraints(&mut self, source: &Pmx) {
        let index = |bone: usize| {
            source
                .bones
                .get(bone)
                .and_then(|bone| self.bones.index(bone.node))
        };
        let mut found = Vec::new();
        for (order, bone) in source.bones.iter().enumerate() {
            let Some(at) = index(order) else {
                continue;
            };
            let stage = match bone.flags.has(PmxBoneFlags::PHYSICS_AFTER) {
                true => ConstraintStage::AfterPhysics,
                false => ConstraintStage::BeforePhysics,
            };
            let place = bone
                .layer
                .saturating_mul(1 << 16)
                .saturating_add(order as i32);
            let rotation = bone.flags.has(PmxBoneFlags::APPEND_ROTATE);
            let translation = bone.flags.has(PmxBoneFlags::APPEND_TRANSLATE);
            if let Some(append) = &bone.append
                && let Some(from) = index(append.parent)
                && (rotation || translation)
                && from != at
            {
                found.push((
                    at,
                    place,
                    stage,
                    PmxRule::Grant {
                        from,
                        ratio: append.ratio,
                        rotation,
                        translation,
                        local: bone.flags.has(PmxBoneFlags::APPEND_LOCAL),
                    },
                ));
            }
            if let Some(ik) = &bone.ik
                && bone.flags.has(PmxBoneFlags::IK)
                && let Some(end) = index(ik.target)
            {
                let links = ik
                    .links
                    .iter()
                    .filter_map(|link| Some((index(link.bone)?, link.limits)))
                    .collect();
                found.push((
                    end,
                    place,
                    stage,
                    PmxRule::Ik {
                        goal: at,
                        links,
                        loops: ik.loops,
                        step: ik.limit_angle,
                    },
                ));
            }
        }
        for (at, order, stage, rule) in found {
            self.add_constraint(at, order, stage, 1.0, |seen| match rule {
                PmxRule::Grant {
                    from,
                    ratio,
                    rotation,
                    translation,
                    local,
                } => Rule::Grant {
                    source: seen(from),
                    ratio,
                    rotation,
                    translation,
                    local,
                },
                PmxRule::Ik {
                    goal,
                    links,
                    loops,
                    step,
                } => Rule::Ik {
                    goal: seen(goal),
                    links: links
                        .into_iter()
                        .map(|(link, limits): (usize, Option<PmxLimits>)| IkLink {
                            bone: seen(link),
                            limits: limits.map(|limits| IkLimits {
                                lower: limits.lower.min(limits.upper),
                                upper: limits.upper.max(limits.lower),
                            }),
                        })
                        .collect(),
                    iterations: loops,
                    step_angle: step,
                },
            });
        }
    }

    fn pmx_physics(&mut self, source: &Pmx) -> Vec<Option<ElementRef>> {
        let mut places: Vec<Option<ElementRef>> = Vec::with_capacity(source.rigid_bodies.len());
        for (index, body) in source.rigid_bodies.iter().enumerate() {
            let at = body
                .bone
                .and_then(|bone| source.bones.get(bone))
                .and_then(|bone| self.bones.index(bone.node));
            let part = match at {
                Some(at) => self.part_for(at),
                None => self.main_part(),
            };
            let Some(part) = part else {
                places.push(None);
                continue;
            };
            let home = Scope::Part(part.clone());
            let bone = at.map(|at| self.seen(at, &home));
            let held = &mut self.mmd_of(&part).bodies;
            let key = KeyMaker::with_taken(held.iter().map(|body| &body.key))
                .make(&body.name, &format!("body-{}", index + 1));
            held.push(MmdBody {
                key: key.clone(),
                name: body.name.clone(),
                english_name: body.english_name.clone(),
                bone,
                group: body.group,
                collision_mask: body.collision_mask,
                shape: match body.shape {
                    PmxShape::Sphere => MmdBodyShape::Sphere,
                    PmxShape::Box => MmdBodyShape::Box,
                    PmxShape::Capsule => MmdBodyShape::Capsule,
                },
                size: body.size,
                position: body.position,
                rotation: unit(body.rotation),
                mass: body.mass,
                linear_damping: body.linear_damping,
                angular_damping: body.angular_damping,
                restitution: body.restitution,
                friction: body.friction,
                dynamics: match body.physics {
                    PmxPhysics::Static => MmdDynamics::Static,
                    PmxPhysics::Dynamic => MmdDynamics::Dynamic,
                    PmxPhysics::DynamicOnBone => MmdDynamics::DynamicOnBone,
                },
            });
            places.push(Some(part.element(key)));
        }
        let body = |index: Option<usize>| index.and_then(|index| places.get(index)?.clone());
        for (index, joint) in source.joints.iter().enumerate() {
            let (first, second) = (body(joint.bodies.0), body(joint.bodies.1));
            let part = [&second, &first]
                .into_iter()
                .flatten()
                .find_map(|place| match &place.scope {
                    Scope::Part(part) => Some(part.clone()),
                    _ => None,
                })
                .or_else(|| self.main_part());
            let Some(part) = part else {
                continue;
            };
            let home = Scope::Part(part.clone());
            let near = |place: Option<ElementRef>| {
                place.map(|place| match place.scope == home {
                    true => ElementRef::local(place.key),
                    false => place,
                })
            };
            let range = |limits: PmxLimits| MmdRange {
                lower: limits.lower,
                upper: limits.upper,
            };
            let held = &mut self.mmd_of(&part).joints;
            let key = KeyMaker::with_taken(held.iter().map(|joint| &joint.key))
                .make(&joint.name, &format!("joint-{}", index + 1));
            held.push(MmdJoint {
                key,
                name: joint.name.clone(),
                english_name: joint.english_name.clone(),
                kind: match PmxJointKind::from_byte(joint.kind).unwrap_or_default() {
                    PmxJointKind::Spring6Dof => MmdJointKind::Spring6Dof,
                    PmxJointKind::SixDof => MmdJointKind::SixDof,
                    PmxJointKind::PointToPoint => MmdJointKind::PointToPoint,
                    PmxJointKind::ConeTwist => MmdJointKind::ConeTwist,
                    PmxJointKind::Slider => MmdJointKind::Slider,
                    PmxJointKind::Hinge => MmdJointKind::Hinge,
                },
                first: near(first),
                second: near(second),
                position: joint.position,
                rotation: unit(joint.rotation),
                translation: range(joint.translation_limits),
                turn: range(joint.rotation_limits),
                translation_spring: joint.translation_spring,
                turn_spring: joint.rotation_spring,
            });
        }
        for (index, soft_body) in source.soft_bodies.iter().enumerate() {
            self.soft_body(index, soft_body, &places);
        }
        places
    }

    fn mmd_of(&mut self, part: &PartRef) -> &mut MmdPart {
        self.parts
            .get_mut(part)
            .expect("bodies are kept with known parts")
            .definition
            .targets
            .mmd
            .get_or_insert_default()
    }

    fn soft_body(&mut self, index: usize, source: &PmxSoftBody, bodies: &[Option<ElementRef>]) {
        let place = source
            .material
            .and_then(|material| self.material_place(MaterialId(material as u32)));
        let found = place.and_then(|place| {
            self.parts.iter().find_map(|(part, held)| {
                let slot = held
                    .definition
                    .materials
                    .iter()
                    .find(|slot| slot.material == place)?;
                Some((part.clone(), slot.key.clone()))
            })
        });
        let Some((place, slot)) = found else {
            self.lose(format!("soft body \"{}\" has no material", source.name));
            return;
        };
        let model = self.model;
        let positions = model
            .extensions
            .get::<Pmx>()
            .map(|pmx| &model.mesh(pmx.mesh).vertices.positions);
        let mesh = &self.parts[&place].mesh;
        let bits = |position: Vec3| (position + Vec3::ZERO).to_array().map(f32::to_bits);
        let mut points: FxHashMap<[u32; 3], u32> = FxHashMap::default();
        for (position, &id) in mesh.positions.iter().zip(mesh.points.iter()) {
            points.entry(bits(*position)).or_insert(id);
        }
        let point = |vertex: u32| {
            let position = *positions?.get(vertex as usize)?;
            points.get(&bits(position)).copied()
        };
        let anchors: Vec<MmdAnchor> = source
            .anchors
            .iter()
            .filter_map(|anchor| {
                Some(MmdAnchor {
                    body: bodies.get(anchor.body).cloned().flatten()?,
                    point: point(anchor.vertex)?,
                    near: anchor.near_mode,
                })
            })
            .collect();
        let pins: BTreeSet<u32> = source.pins.iter().filter_map(|&pin| point(pin)).collect();
        let (config, cluster) = (&source.config, &source.cluster);
        let stiffness = &source.material_stiffness;
        let has = |flag| source.flags.has(flag);
        let held = &mut self.mmd_of(&place).soft_bodies;
        let key = KeyMaker::with_taken(held.iter().map(|body| &body.key))
            .make(&source.name, &format!("soft-body-{}", index + 1));
        held.push(MmdSoftBody {
            key,
            name: source.name.clone(),
            english_name: source.english_name.clone(),
            shape: match source.shape {
                PmxSoftBodyShape::TriMesh => MmdSoftBodyShape::TriMesh,
                PmxSoftBodyShape::Rope => MmdSoftBodyShape::Rope,
            },
            material: Some(slot),
            group: source.group,
            collision_mask: source.collision_mask,
            bending_links: has(PmxSoftBodyFlags::BENDING_LINKS),
            clusters: has(PmxSoftBodyFlags::CLUSTERS),
            link_crossing: has(PmxSoftBodyFlags::LINK_CROSSING),
            bending_distance: source.bending_distance,
            cluster_count: source.cluster_count,
            mass: source.total_mass,
            margin: source.collision_margin,
            aero_model: match source.aero_model {
                PmxAeroModel::VertexPoint => MmdAeroModel::VertexPoint,
                PmxAeroModel::VertexTwoSided => MmdAeroModel::VertexTwoSided,
                PmxAeroModel::VertexOneSided => MmdAeroModel::VertexOneSided,
                PmxAeroModel::FaceTwoSided => MmdAeroModel::FaceTwoSided,
                PmxAeroModel::FaceOneSided => MmdAeroModel::FaceOneSided,
            },
            config: MmdSoftBodyConfig {
                velocity_correction: config.velocity_correction,
                damping: config.damping,
                drag: config.drag,
                lift: config.lift,
                pressure: config.pressure,
                volume_conservation: config.volume_conservation,
                dynamic_friction: config.dynamic_friction,
                pose_matching: config.pose_matching,
                rigid_contact_hardness: config.rigid_contact_hardness,
                kinetic_contact_hardness: config.kinetic_contact_hardness,
                soft_contact_hardness: config.soft_contact_hardness,
                anchor_hardness: config.anchor_hardness,
            },
            cluster: MmdClusterConfig {
                soft_rigid_hardness: cluster.soft_rigid_hardness,
                soft_kinetic_hardness: cluster.soft_kinetic_hardness,
                soft_soft_hardness: cluster.soft_soft_hardness,
                soft_rigid_impulse_split: cluster.soft_rigid_impulse_split,
                soft_kinetic_impulse_split: cluster.soft_kinetic_impulse_split,
                soft_soft_impulse_split: cluster.soft_soft_impulse_split,
            },
            iterations: MmdSolverSteps {
                velocity: source.iterations.velocity,
                position: source.iterations.position,
                drift: source.iterations.drift,
                cluster: source.iterations.cluster,
            },
            stiffness: MmdStiffness {
                linear: stiffness.linear_stiffness,
                area: stiffness.area_stiffness,
                volume: stiffness.volume_stiffness,
            },
            anchors,
            pins,
        });
    }
}

enum PmxRule {
    Grant {
        from: usize,
        ratio: f32,
        rotation: bool,
        translation: bool,
        local: bool,
    },
    Ik {
        goal: usize,
        links: Vec<(usize, Option<PmxLimits>)>,
        loops: u32,
        step: f32,
    },
}

fn unit(rotation: Quat) -> Quat {
    match rotation.is_finite() && rotation.length_squared() > f32::MIN_POSITIVE {
        true => rotation.normalize(),
        false => Quat::IDENTITY,
    }
}
