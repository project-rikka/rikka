use std::collections::BTreeMap;

use glam::{Quat, Vec3, Vec4};
use rikka_mmd::{
    Pmx, PmxAeroModel, PmxAnchor, PmxAppend, PmxBlend, PmxBone, PmxBoneFlags, PmxBoneOffset,
    PmxClusterConfig, PmxDisplayFrame, PmxDisplayTarget, PmxGroupOffset, PmxIk, PmxIkLink,
    PmxImpulseOffset, PmxJoint, PmxJointKind, PmxLimits, PmxMaterial, PmxMaterialFlags,
    PmxMaterialOffset, PmxMorph, PmxOffsets, PmxPanel, PmxPhysics, PmxRigidBody, PmxShape,
    PmxSoftBody, PmxSoftBodyConfig, PmxSoftBodyFlags, PmxSoftBodyIterations, PmxSoftBodyMaterial,
    PmxSoftBodyShape, PmxSphereMode, PmxSpherical, PmxTail, PmxToon, PmxUvOffset, PmxVertices,
    PmxWeight,
};
use rikka_model_core::{
    INFLUENCES, Mesh as ModelMesh, MeshId, MorphTarget, Node, Repeats, Skin, Submesh, Transform,
    Vertices,
};
use rikka_rk3d::{
    AttributeValues, DisplayItem, ElementRef, Expression, Key, MaterialBind, MaterialOperation,
    MaterialProperty, MmdAeroModel, MmdBody, MmdBodyShape, MmdBone, MmdDynamics, MmdJointKind,
    MmdMaterial, MmdPanel, MmdPart, MmdSoftBody, MmdSoftBodyShape, MmdSphere, MmdTail, MmdToon,
    MorphBind, Names, Owner, Part, PartRef, Role, Rule, Scope, Skinning, Worn,
};
use rustc_hash::{FxHashMap, FxHashSet};

use super::Scene;
use super::mesh::{Surface, arranged_corners, corner_vertices, vertices_by_point};
use crate::displayed::to_displayed;
use crate::error::{Error, Result};
use crate::mmd_names;
use crate::skinning::{carried, joint_bone};

pub(crate) const ENGLISH: &str = "mmd-en";
pub(crate) const MORE_UVS: [&str; 4] = ["mmd-uv-1", "mmd-uv-2", "mmd-uv-3", "mmd-uv-4"];

pub(crate) fn english(names: &Names) -> String {
    names.get(ENGLISH).cloned().unwrap_or_default()
}

#[derive(Default)]
struct Joined {
    mesh: ModelMesh,
    vertices: PmxVertices,
    runs: Vec<(PartRef, Key)>,
    parts: Vec<JoinedPart>,
}

struct JoinedPart {
    place: PartRef,
    first: u32,
    surface: Surface,
}

impl Scene<'_> {
    pub(super) fn add_mmd(&mut self) -> Result<()> {
        let bones = self.mmd_bones();
        let expressed = self.expressed_morphs();
        let worn: Vec<(PartRef, Worn)> = self
            .resolved
            .parts
            .iter()
            .map(|(place, worn)| (place.clone(), worn.clone()))
            .collect();
        let mut joined = Joined::default();
        for (place, worn) in worn {
            let Some(part) = self.document.part(&place) else {
                continue;
            };
            if let Some(surface) = self.surface(&place, part, &worn, &expressed) {
                self.join(&mut joined, place, part, surface, &bones);
            }
        }
        if joined.mesh.vertices.is_empty() {
            return Err(Error::NoMesh);
        }
        self.order_runs(&mut joined);

        let materials = self.mmd_materials(&joined);
        let textures: Vec<String> = self
            .builder
            .model()
            .images
            .iter()
            .map(|image| image.name.clone())
            .collect();
        let mut bodies = Bodies::default();
        self.mmd_physics(&joined, &bones, &mut bodies);
        let morphs = self.mmd_morphs(&mut joined, &bones, &bodies);
        let target = self.document.targets.mmd.clone().unwrap_or_default();
        let info = &self.document.info;
        let mut pmx = Pmx {
            name: info.name.clone(),
            english_name: target.english_name.clone(),
            comment: target.comment.clone(),
            english_comment: target.english_comment.clone(),
            root: self.root,
            textures,
            vertices: std::mem::take(&mut joined.vertices),
            materials,
            bones: bones.list,
            display_frames: self.frames(&bones.index, &morphs.index),
            morphs: morphs.list,
            rigid_bodies: bodies.list,
            joints: bodies.joints,
            soft_bodies: bodies.soft_bodies,
            ..Pmx::default()
        };
        joined.mesh.name.clone_from(&info.name);
        let mesh: MeshId = self.builder.add_mesh(joined.mesh);
        pmx.mesh = mesh;
        let skin = self.builder.add_skin(Skin {
            joints: pmx.bones.iter().map(|bone| bone.node).collect(),
            inverse_bind: pmx
                .bones
                .iter()
                .map(|bone| glam::Mat4::from_translation(-bone.position))
                .collect(),
            skeleton: Some(self.root),
            ..Skin::new(info.name.clone())
        });
        let root = &mut self.builder.model_mut().nodes[self.root.index()];
        root.mesh = Some(mesh);
        root.skin = Some(skin);
        root.morph_weights = vec![0.0; pmx.morphs.len()];
        self.builder.extend_with(pmx);
        Ok(())
    }

    fn join(
        &mut self,
        joined: &mut Joined,
        place: PartRef,
        part: &Part,
        surface: Surface,
        bones: &Bones,
    ) {
        let first = joined.mesh.vertices.len() as u32;
        let source = &surface.source;
        let mesh = &surface.mesh;
        let count = mesh.vertices.len();
        let home = Scope::Part(place.clone());
        let attached = part
            .definition
            .attach
            .as_ref()
            .and_then(|bone| self.rig.index(&bone.resolved(&home)))
            .map_or(0, |index| bones.joints[index]);

        extend(&mut joined.mesh.vertices, &mesh.vertices, count);
        for (vertex, &point) in surface.vertex_points.iter().enumerate().take(count) {
            let point = point as usize;
            let code = source.skinning.get(point).copied().unwrap_or(0);
            let blend = Skinning::from_code(code).unwrap_or_default();
            let place = first as usize + vertex;
            let mut row: Vec<(u16, f32)> = mesh
                .vertices
                .influences(vertex)
                .into_iter()
                .flatten()
                .filter(|(_, weight)| *weight > 0.0)
                .map(|(joint, weight)| (bones.joints[joint as usize], weight))
                .collect();
            if blend == Skinning::Spherical
                && let Some(weights) = &source.weights
            {
                let own: Vec<(u16, f32)> = weights
                    .row(point)
                    .filter_map(|(joint, weight)| {
                        let joint = weights.joints[joint as usize].resolved(&home);
                        Some((bones.joints[self.rig.index(&joint)?], weight))
                    })
                    .collect();
                if own.len() == 2 {
                    row = own;
                }
            }
            if row.is_empty() {
                row.push((attached, 1.0));
            }
            joined.mesh.vertices.set_influences(place, &row);
            let spherical = source
                .spherical
                .points
                .binary_search(&source.points[point])
                .ok()
                .filter(|_| blend == Skinning::Spherical && row.len() == 2);
            joined.vertices.weights.push(match (blend, row.len()) {
                (Skinning::DualQuaternion, _) => PmxWeight::Quaternion,
                (Skinning::Spherical, _) if spherical.is_some() => PmxWeight::Spherical,
                (_, 1) => PmxWeight::One,
                (_, 2) => PmxWeight::Two,
                _ => PmxWeight::Four,
            });
            if let Some(row) = spherical {
                joined.vertices.spherical.push(PmxSpherical {
                    vertex: place as u32,
                    centre: source.spherical.centers[row],
                    radius0: source.spherical.first_radii[row],
                    radius1: source.spherical.second_radii[row],
                });
            }
            joined
                .vertices
                .edge_scales
                .push(source.outline_scale.get(point).copied().unwrap_or(1.0));
        }
        self.more_uvs(joined, &surface, first as usize);
        for (submesh, slot) in mesh.submeshes.iter().zip(&surface.slots) {
            let start = submesh.first_index as usize;
            let indices = &mesh.indices[start..start + submesh.index_count as usize];
            joined.mesh.submeshes.push(Submesh {
                first_index: joined.mesh.indices.len() as u32,
                ..submesh.clone()
            });
            joined
                .mesh
                .indices
                .extend(indices.iter().map(|index| index + first));
            joined.runs.push((place.clone(), slot.clone()));
        }
        joined.parts.push(JoinedPart {
            place,
            first,
            surface,
        });
    }

    fn more_uvs(&mut self, joined: &mut Joined, surface: &Surface, first: usize) {
        let count = surface.mesh.vertices.len();
        for (set, name) in MORE_UVS.iter().enumerate() {
            let held =
                surface.source.attributes.get(*name).and_then(|attribute| {
                    match &attribute.values {
                        AttributeValues::Color(values) => Some(values),
                        _ => None,
                    }
                });
            let sets = &mut joined.vertices.additional_uvs;
            if held.is_some() {
                while sets.len() <= set {
                    sets.push(vec![Vec4::ZERO; first]);
                }
            }
            if let Some(values) = sets.get_mut(set) {
                values.extend((0..count).map(|vertex| {
                    held.map_or(Vec4::ZERO, |held| {
                        held[surface.vertex_points[vertex] as usize]
                    })
                }));
            }
        }
    }

    fn order_runs(&self, joined: &mut Joined) {
        let wanted = self
            .document
            .targets
            .mmd
            .as_ref()
            .map(|mmd| mmd.materials.as_slice())
            .unwrap_or_default();
        let mut order: Vec<usize> = (0..joined.runs.len()).collect();
        order.sort_by_key(|&run| {
            let (part, slot) = &joined.runs[run];
            wanted
                .iter()
                .position(|held| held.part == *part && held.material == *slot)
                .unwrap_or(usize::MAX)
        });
        let mut indices = Vec::with_capacity(joined.mesh.indices.len());
        let mut submeshes = Vec::with_capacity(order.len());
        for &run in &order {
            let submesh = &joined.mesh.submeshes[run];
            let start = submesh.first_index as usize;
            submeshes.push(Submesh {
                first_index: indices.len() as u32,
                ..submesh.clone()
            });
            indices.extend_from_slice(
                &joined.mesh.indices[start..start + submesh.index_count as usize],
            );
        }
        joined.runs = order.iter().map(|&run| joined.runs[run].clone()).collect();
        joined.mesh.indices = indices;
        joined.mesh.submeshes = submeshes;
    }

    fn mmd_materials(&mut self, joined: &Joined) -> Vec<PmxMaterial> {
        let mut result = Vec::with_capacity(joined.runs.len());
        for ((place, slot), submesh) in joined.runs.iter().zip(&joined.mesh.submeshes) {
            let shown = self
                .resolved
                .parts
                .get(place)
                .and_then(|worn| worn.materials.get(slot))
                .cloned();
            let source = shown.as_ref().and_then(|material| {
                self.source_material(material)
                    .map(|(owner, source)| (owner, source.clone()))
            });
            let mut material = match submesh.material {
                Some(id) => PmxMaterial::derived(self.builder.model(), id),
                None => PmxMaterial::default(),
            };
            if let Some((owner, source)) = source {
                if let Some(mmd) = &source.targets.mmd {
                    material = self.mmd_material(&Scope::Owner(owner), mmd);
                }
                material.name.clone_from(&source.name);
                material.english_name = english(&source.names);
            }
            result.push(material);
        }
        result
    }

    fn mmd_material(&mut self, home: &Scope, source: &MmdMaterial) -> PmxMaterial {
        let mut flags = PmxMaterialFlags::default();
        for (flag, is_set) in [
            (PmxMaterialFlags::DOUBLE_SIDED, source.double_sided),
            (PmxMaterialFlags::GROUND_SHADOW, source.ground_shadow),
            (PmxMaterialFlags::CASTS_SHADOW, source.casts_shadow),
            (PmxMaterialFlags::RECEIVES_SHADOW, source.receives_shadow),
            (PmxMaterialFlags::OUTLINE, source.outline),
            (PmxMaterialFlags::VERTEX_COLOR, source.vertex_color),
            (PmxMaterialFlags::POINTS, source.points),
            (PmxMaterialFlags::LINES, source.lines),
        ] {
            flags.set(flag, is_set);
        }
        let mut texture = |image: &ElementRef| {
            self.held_image(&image.resolved(home))
                .map(|image| image.index())
        };
        PmxMaterial {
            name: String::new(),
            english_name: String::new(),
            diffuse: source.diffuse,
            specular: source.specular,
            specular_power: source.specular_power,
            ambient: source.ambient,
            flags,
            edge_color: source.edge_color,
            edge_size: source.edge_size,
            texture: source.texture.as_ref().and_then(&mut texture),
            sphere: source.sphere.as_ref().and_then(&mut texture),
            sphere_mode: match source.sphere_mode {
                MmdSphere::None => PmxSphereMode::None,
                MmdSphere::Multiply => PmxSphereMode::Multiply,
                MmdSphere::Add => PmxSphereMode::Add,
                MmdSphere::SubTexture => PmxSphereMode::SubTexture,
            },
            toon: match &source.toon {
                MmdToon::None => PmxToon::Texture(None),
                MmdToon::Shared { index } => PmxToon::Shared(*index),
                MmdToon::Texture { image } => PmxToon::Texture(texture(image)),
            },
            memo: source.memo.clone(),
        }
    }

    fn frames(
        &self,
        bones: &FxHashMap<ElementRef, usize>,
        morphs: &FxHashMap<Key, usize>,
    ) -> Vec<PmxDisplayFrame> {
        let home = Scope::Owner(Owner::Body);
        let Some(target) = &self.document.targets.mmd else {
            return Vec::new();
        };
        target
            .frames
            .iter()
            .map(|frame| PmxDisplayFrame {
                name: frame.name.clone(),
                english_name: frame.english_name.clone(),
                special: frame.special,
                targets: frame
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        DisplayItem::Bone { bone } => bones
                            .get(&bone.resolved(&home))
                            .copied()
                            .map(PmxDisplayTarget::Bone),
                        DisplayItem::Expression { expression } => {
                            morphs.get(expression).copied().map(PmxDisplayTarget::Morph)
                        }
                    })
                    .collect(),
            })
            .collect()
    }
}

fn extend(into: &mut Vertices, from: &Vertices, count: usize) {
    let before = into.positions.len();
    fn fill<T: Copy>(into: &mut Vec<T>, from: &[T], before: usize, count: usize, default: T) {
        if into.is_empty() && from.is_empty() {
            return;
        }
        into.resize(before, default);
        into.extend_from_slice(from);
        into.resize(before + count, default);
    }
    fill(&mut into.normals, &from.normals, before, count, Vec3::Y);
    fill(&mut into.tangents, &from.tangents, before, count, Vec4::X);
    fill(&mut into.uvs, &from.uvs, before, count, glam::Vec2::ZERO);
    fill(&mut into.colors, &from.colors, before, count, [255; 4]);
    into.positions.extend_from_slice(&from.positions);
    into.joints.resize(before + count, [0; INFLUENCES]);
    into.weights.resize(before + count, Vec4::ZERO);
}

struct Bones {
    list: Vec<PmxBone>,
    index: FxHashMap<ElementRef, usize>,
    joints: Vec<u16>,
}

impl Scene<'_> {
    fn mmd_bones(&mut self) -> Bones {
        let home = Scope::Owner(Owner::Body);
        let target = self.document.targets.mmd.as_ref();
        let listed: Vec<MmdBone> = target.map(|mmd| mmd.bones.clone()).unwrap_or_default();
        let mut order: Vec<usize> = listed
            .iter()
            .filter_map(|held| self.rig.index(&held.bone.resolved(&home)))
            .collect();
        order.extend(
            (0..self.rig.len())
                .filter(|index| !order.contains(index))
                .collect::<Vec<_>>(),
        );
        let mut places = vec![0usize; order.len()];
        for (place, &index) in order.iter().enumerate() {
            places[index] = place;
        }
        let is_foreign = listed.is_empty();
        let mut list: Vec<PmxBone> = order
            .iter()
            .map(|&index| {
                let bone = self.rig.bone(index);
                let held = listed
                    .iter()
                    .find(|held| self.rig.index(&held.bone.resolved(&home)) == Some(index));
                let mut result = PmxBone {
                    name: match bone.human.filter(|_| is_foreign) {
                        Some(human) => mmd_names::bone(human).to_owned(),
                        None => bone.name.clone(),
                    },
                    english_name: english(&bone.names),
                    node: self.bones[index],
                    position: self.rig.position(index),
                    parent: self.rig.parent(index).map(|parent| places[parent]),
                    ..PmxBone::default()
                };
                match held {
                    Some(held) => self.describe_bone(&mut result, held, index, &places),
                    None => self.plain_bone(&mut result, index, &places),
                }
                result
            })
            .collect();
        let mut joints: Vec<u16> = places.iter().map(|&place| place as u16).collect();
        for (home, constraint) in self.constraints() {
            self.constrain(&mut list, &places, &home, &constraint);
        }
        if is_foreign {
            self.add_standard_bones(&mut list, &places, &mut joints);
        }
        Bones {
            index: (0..self.rig.len())
                .map(|index| (self.rig.place(index).clone(), places[index]))
                .collect(),
            list,
            joints,
        }
    }

    fn describe_bone(&self, bone: &mut PmxBone, held: &MmdBone, index: usize, places: &[usize]) {
        let home = Scope::Owner(Owner::Body);
        let turn = self.rig.axes(index);
        bone.layer = held.layer;
        for (flag, is_set) in [
            (PmxBoneFlags::ROTATABLE, held.rotatable),
            (PmxBoneFlags::TRANSLATABLE, held.translatable),
            (PmxBoneFlags::VISIBLE, held.visible),
            (PmxBoneFlags::OPERABLE, held.operable),
            (PmxBoneFlags::PHYSICS_AFTER, held.after_physics),
            (PmxBoneFlags::FIXED_AXIS, held.fixed_axis.is_some()),
            (PmxBoneFlags::LOCAL_AXES, held.local_axes.is_some()),
            (
                PmxBoneFlags::EXTERNAL_PARENT,
                held.external_parent.is_some(),
            ),
            (
                PmxBoneFlags::TAIL_IS_BONE,
                !matches!(held.tail, MmdTail::Offset { .. }),
            ),
        ] {
            bone.flags.set(flag, is_set);
        }
        bone.tail = match &held.tail {
            MmdTail::None => PmxTail::Bone(None),
            MmdTail::Offset { offset } => PmxTail::Offset(turn * *offset),
            MmdTail::Bone { bone } => PmxTail::Bone(
                self.rig
                    .index(&bone.resolved(&home))
                    .map(|index| places[index]),
            ),
        };
        bone.fixed_axis = held.fixed_axis.map(|axis| turn * axis);
        bone.local_axes = held.local_axes.map(|[x, z]| (turn * x, turn * z));
        bone.external_parent = held.external_parent;
    }

    fn plain_bone(&self, bone: &mut PmxBone, index: usize, places: &[usize]) {
        let source = self.rig.bone(index);
        for flag in [
            PmxBoneFlags::ROTATABLE,
            PmxBoneFlags::VISIBLE,
            PmxBoneFlags::OPERABLE,
        ] {
            bone.flags.set(flag, true);
        }
        bone.tail = match (source.tail, self.rig.children(index).next()) {
            (Some(tail), _) => PmxTail::Offset(self.rig.axes(index) * tail),
            (None, Some(child)) => {
                bone.flags.set(PmxBoneFlags::TAIL_IS_BONE, true);
                PmxTail::Bone(Some(places[child]))
            }
            (None, None) => PmxTail::Offset(Vec3::ZERO),
        };
    }

    fn constrain(
        &mut self,
        list: &mut [PmxBone],
        places: &[usize],
        home: &Scope,
        constraint: &rikka_rk3d::Constraint,
    ) {
        let place = |bone: &ElementRef| {
            self.rig
                .index(&bone.resolved(home))
                .map(|index| places[index])
        };
        let Some(own) = place(&constraint.bone) else {
            return;
        };
        let mut append = |source: &ElementRef, ratio: f32, rotates, moves, is_local| {
            let Some(parent) = place(source) else {
                return false;
            };
            let bone = &mut list[own];
            bone.append = Some(PmxAppend { parent, ratio });
            bone.flags.set(PmxBoneFlags::APPEND_ROTATE, rotates);
            bone.flags.set(PmxBoneFlags::APPEND_TRANSLATE, moves);
            bone.flags.set(PmxBoneFlags::APPEND_LOCAL, is_local);
            true
        };
        let is_kept = match &constraint.rule {
            Rule::Grant {
                source,
                ratio,
                rotation,
                translation,
                local,
            } => {
                let share = ratio * constraint.weight;
                append(source, share, *rotation, *translation, *local)
            }
            Rule::Rotation { sources, .. } if sources.len() == 1 => {
                append(&sources[0].bone, constraint.weight, true, false, false)
            }
            Rule::Roll { source, .. } => append(source, constraint.weight, true, false, false),
            Rule::Ik {
                goal,
                links,
                iterations,
                step_angle,
            } => match place(goal) {
                Some(goal) => {
                    let links = links
                        .iter()
                        .filter_map(|link| {
                            Some(PmxIkLink {
                                bone: place(&link.bone)?,
                                limits: link.limits.map(|limits| PmxLimits {
                                    lower: limits.lower,
                                    upper: limits.upper,
                                }),
                            })
                        })
                        .collect();
                    let bone = &mut list[goal];
                    bone.flags.set(PmxBoneFlags::IK, true);
                    bone.ik = Some(PmxIk {
                        target: own,
                        loops: *iterations,
                        limit_angle: *step_angle,
                        links,
                    });
                    true
                }
                None => false,
            },
            _ => false,
        };
        if !is_kept || matches!(constraint.rule, Rule::Roll { .. }) {
            self.lose(format!(
                "constraint \"{}\" is not the same in MMD",
                constraint.key
            ));
        }
    }

    fn add_standard_bones(
        &mut self,
        list: &mut Vec<PmxBone>,
        places: &[usize],
        joints: &mut [u16],
    ) {
        use rikka_model_core::HumanBone as Human;
        let human = |human: Human| {
            (0..self.rig.len()).find(|&index| self.rig.bone(index).human == Some(human))
        };
        let Some(hips) = human(Human::Hips) else {
            return;
        };
        let height = self.rig.position(hips).y;
        let mut add =
            |list: &mut Vec<PmxBone>, name: &str, position: Vec3, parent: Option<usize>| {
                let mut node = Node::new(name);
                node.parent = Some(self.root);
                let mut flags = PmxBoneFlags::default();
                for flag in [
                    PmxBoneFlags::ROTATABLE,
                    PmxBoneFlags::VISIBLE,
                    PmxBoneFlags::OPERABLE,
                ] {
                    flags.set(flag, true);
                }
                list.push(PmxBone {
                    name: name.to_owned(),
                    node: self.builder.add_node(node),
                    position,
                    parent,
                    flags,
                    ..PmxBone::default()
                });
                list.len() - 1
            };
        let moves = |bone: &mut PmxBone| bone.flags.set(PmxBoneFlags::TRANSLATABLE, true);
        let all = add(list, mmd_names::ALL_PARENT, Vec3::ZERO, None);
        moves(&mut list[all]);
        let center = Vec3::new(0.0, height * mmd_names::CENTER_HEIGHT, 0.0);
        let center = add(list, mmd_names::CENTER, center, Some(all));
        moves(&mut list[center]);
        let groove_height = Vec3::new(0.0, height * mmd_names::GROOVE_HEIGHT, 0.0);
        let groove = add(list, mmd_names::GROOVE, groove_height, Some(center));
        moves(&mut list[groove]);
        let waist = places[hips];
        let above = list[waist].parent;
        list[waist].parent = Some(groove);
        if let Some(above) = above {
            list[above].parent = list[above].parent.or(Some(all));
        }
        let lower = add(
            list,
            mmd_names::LOWER_BODY,
            self.rig.position(hips),
            Some(waist),
        );
        joints[hips] = lower as u16;
        let sides = [
            [
                Human::LeftUpperLeg,
                Human::LeftLowerLeg,
                Human::LeftFoot,
                Human::LeftToes,
            ],
            [
                Human::RightUpperLeg,
                Human::RightLowerLeg,
                Human::RightFoot,
                Human::RightToes,
            ],
        ];
        for (legs, [foot_goal, toe_goal]) in sides.into_iter().zip(mmd_names::LEG_GOALS) {
            let [Some(thigh), Some(knee), Some(foot), toes] = legs.map(human) else {
                continue;
            };
            list[places[thigh]].parent = Some(lower);
            let goal = add(list, foot_goal, self.rig.position(foot), Some(all));
            moves(&mut list[goal]);
            list[goal].flags.set(PmxBoneFlags::IK, true);
            list[goal].layer = 1;
            list[goal].ik = Some(PmxIk {
                target: places[foot],
                loops: mmd_names::LEG_LOOPS,
                limit_angle: mmd_names::LEG_STEP,
                links: vec![
                    PmxIkLink {
                        bone: places[knee],
                        limits: Some(PmxLimits {
                            lower: Vec3::new(0.0, 0.0, 0.0),
                            upper: Vec3::new(std::f32::consts::PI, 0.0, 0.0),
                        }),
                    },
                    PmxIkLink {
                        bone: places[thigh],
                        limits: None,
                    },
                ],
            });
            if let Some(toes) = toes {
                let toe = add(list, toe_goal, self.rig.position(toes), Some(goal));
                moves(&mut list[toe]);
                list[toe].flags.set(PmxBoneFlags::IK, true);
                list[toe].layer = 1;
                list[toe].ik = Some(PmxIk {
                    target: places[toes],
                    loops: mmd_names::TOE_LOOPS,
                    limit_angle: mmd_names::LEG_STEP,
                    links: vec![PmxIkLink {
                        bone: places[foot],
                        limits: None,
                    }],
                });
            }
        }
        for index in 0..list.len() {
            let parent = list[index].parent;
            let (node, position) = (list[index].node, list[index].position);
            let (above, base) = match parent {
                Some(parent) => (list[parent].node, list[parent].position),
                None => (self.root, Vec3::ZERO),
            };
            if self.builder.model().node(node).parent != Some(above) {
                self.builder.attach(above, node);
            }
            self.builder.model_mut().nodes[node.index()].transform =
                Transform::from_translation(position - base);
        }
    }
}

struct Morphs {
    list: Vec<PmxMorph>,
    index: FxHashMap<Key, usize>,
}

impl Scene<'_> {
    fn mmd_morphs(&mut self, joined: &mut Joined, bones: &Bones, bodies: &Bodies) -> Morphs {
        let document = self.document;
        let expressions = &document.body.expressions;
        let mut morphs = Morphs {
            list: Vec::new(),
            index: expressions
                .iter()
                .enumerate()
                .map(|(index, expression)| (expression.key.clone(), index))
                .collect(),
        };
        let mut helpers: Vec<(PmxMorph, MorphTarget)> = Vec::new();
        for expression in expressions {
            let (name, panel) = mmd_names::morph(expression);
            let mut kinds = self.offsets(joined, expression, bones, bodies, &morphs.index);
            let own = match kinds.len() {
                0 => (PmxOffsets::Vertex, MorphTarget::new(name.clone())),
                1 => kinds.remove(0),
                _ => {
                    let mut group = Vec::new();
                    for (at, (offsets, target)) in kinds.into_iter().enumerate() {
                        if let PmxOffsets::Group(included) = offsets {
                            group.extend(included);
                            continue;
                        }
                        group.push(PmxGroupOffset {
                            morph: expressions.len() + helpers.len(),
                            ratio: 1.0,
                        });
                        let helper = PmxMorph {
                            name: format!("{name}+{at}"),
                            english_name: String::new(),
                            panel: PmxPanel::Hidden,
                            offsets,
                        };
                        helpers.push((helper, target));
                    }
                    (PmxOffsets::Group(group), MorphTarget::new(name.clone()))
                }
            };
            let (offsets, mut target) = own;
            target.name.clone_from(&name);
            morphs.list.push(PmxMorph {
                name,
                english_name: english(&expression.names),
                panel,
                offsets,
            });
            joined.mesh.morph_targets.push(target);
        }
        for (morph, target) in helpers {
            morphs.list.push(morph);
            joined.mesh.morph_targets.push(target);
        }
        morphs
    }

    fn offsets(
        &mut self,
        joined: &Joined,
        expression: &Expression,
        bones: &Bones,
        bodies: &Bodies,
        index: &FxHashMap<Key, usize>,
    ) -> Vec<(PmxOffsets, MorphTarget)> {
        let home = Scope::Owner(Owner::Body);
        let mut kinds = Vec::new();
        let mut add = |offsets: PmxOffsets| kinds.push((offsets, MorphTarget::default()));
        let groups: Vec<PmxGroupOffset> = group(&expression.expressions, index);
        if !groups.is_empty() {
            add(PmxOffsets::Group(groups));
        }
        let moved: Vec<PmxBoneOffset> = expression
            .bones
            .iter()
            .filter_map(|bind| {
                let place = bind.bone.resolved(&home);
                let rig = self.rig.index(&place)?;
                let turn = self.rig.axes(rig);
                Some(PmxBoneOffset {
                    bone: *bones.index.get(&place)?,
                    translation: self.rig.parent_axes(rig) * bind.translation,
                    rotation: turn * bind.rotation * turn.inverse(),
                })
            })
            .collect();
        if !moved.is_empty() {
            add(PmxOffsets::Bone(moved));
        }
        let painted = self.material_offsets(joined, expression);
        if !painted.is_empty() {
            add(PmxOffsets::Material(painted));
        }
        if let Some(mmd) = &expression.mmd {
            let flips = group(&mmd.flips, index);
            if !flips.is_empty() {
                add(PmxOffsets::Flip(flips));
            }
            let impulses: Vec<PmxImpulseOffset> = mmd
                .impulses
                .iter()
                .filter_map(|impulse| {
                    Some(PmxImpulseOffset {
                        body: *bodies.index.get(&impulse.body.resolved(&home))?,
                        local: impulse.local,
                        velocity: impulse.velocity,
                        torque: impulse.torque,
                    })
                })
                .collect();
            if !impulses.is_empty() {
                add(PmxOffsets::Impulse(impulses));
            }
        }
        let uvs = uv_offsets(joined, &expression.morphs);
        if !uvs.is_empty() {
            add(PmxOffsets::Uv {
                channel: 0,
                offsets: uvs,
            });
        }
        let target = vertex_offsets(joined, &expression.morphs);
        if !target.vertices.is_empty() {
            kinds.push((PmxOffsets::Vertex, target));
        }
        if !expression.textures.is_empty() {
            self.lose(format!(
                "expression \"{}\" moves a texture, which MMD cannot",
                expression.name
            ));
        }
        kinds
    }

    fn material_offsets(
        &mut self,
        joined: &Joined,
        expression: &Expression,
    ) -> Vec<PmxMaterialOffset> {
        let home = Scope::Owner(Owner::Body);
        let mut result: Vec<PmxMaterialOffset> = Vec::new();
        for bind in &expression.materials {
            let shown = bind
                .material
                .as_ref()
                .map(|material| material.resolved(&home));
            let runs: Vec<Option<usize>> = match &shown {
                None => vec![None],
                Some(material) => (0..joined.runs.len())
                    .filter(|&run| {
                        let (part, slot) = &joined.runs[run];
                        self.resolved
                            .parts
                            .get(part)
                            .and_then(|worn| worn.materials.get(slot))
                            == Some(material)
                    })
                    .map(Some)
                    .collect(),
            };
            for run in runs {
                let base = run
                    .and_then(|run| joined.mesh.submeshes[run].material)
                    .map(|id| self.builder.model().material(id).base_color);
                let Some((blend, value)) = blended(bind, base) else {
                    self.lose(format!(
                        "expression \"{}\" moves a value MMD lacks",
                        expression.name
                    ));
                    continue;
                };
                let known = result
                    .iter()
                    .position(|held| held.material == run && held.blend == blend);
                let place = known.unwrap_or_else(|| {
                    result.push(neutral(run, blend));
                    result.len() - 1
                });
                paint(&mut result[place], bind.property, value);
            }
        }
        result
    }
}

fn group(
    binds: &[rikka_rk3d::ExpressionBind],
    index: &FxHashMap<Key, usize>,
) -> Vec<PmxGroupOffset> {
    binds
        .iter()
        .filter_map(|bind| {
            Some(PmxGroupOffset {
                morph: *index.get(&bind.expression)?,
                ratio: bind.weight,
            })
        })
        .collect()
}

fn blended(bind: &MaterialBind, base: Option<Vec4>) -> Option<(PmxBlend, Vec4)> {
    let value = |at: usize| bind.value.get(at).copied().unwrap_or(0.0);
    let value = Vec4::new(value(0), value(1), value(2), value(3));
    match (bind.operation, bind.property) {
        (_, MaterialProperty::ShadeColor)
        | (_, MaterialProperty::MatcapColor)
        | (_, MaterialProperty::RimColor)
        | (_, MaterialProperty::EmissiveColor) => None,
        (MaterialOperation::Multiply, _) => Some((PmxBlend::Multiply, value)),
        (MaterialOperation::Add, _) => Some((PmxBlend::Add, value)),
        (MaterialOperation::Target, MaterialProperty::BaseColor) => {
            Some((PmxBlend::Add, to_displayed(value) - to_displayed(base?)))
        }
        (MaterialOperation::Target, _) => None,
    }
}

fn neutral(material: Option<usize>, blend: PmxBlend) -> PmxMaterialOffset {
    let value = match blend {
        PmxBlend::Multiply => 1.0,
        PmxBlend::Add => 0.0,
    };
    PmxMaterialOffset {
        material,
        blend,
        diffuse: Vec4::splat(value),
        specular: Vec3::splat(value),
        specular_power: value,
        ambient: Vec3::splat(value),
        edge_color: Vec4::splat(value),
        edge_size: value,
        texture_tint: Vec4::splat(value),
        sphere_tint: Vec4::splat(value),
        toon_tint: Vec4::splat(value),
    }
}

fn paint(offset: &mut PmxMaterialOffset, property: MaterialProperty, value: Vec4) {
    match property {
        MaterialProperty::BaseColor => offset.diffuse = value,
        MaterialProperty::SpecularColor => offset.specular = value.truncate(),
        MaterialProperty::SpecularPower => offset.specular_power = value.x,
        MaterialProperty::AmbientColor => offset.ambient = value.truncate(),
        MaterialProperty::OutlineColor => offset.edge_color = value,
        MaterialProperty::OutlineWidth => offset.edge_size = value.x,
        MaterialProperty::TextureTint => offset.texture_tint = value,
        MaterialProperty::SphereTint => offset.sphere_tint = value,
        MaterialProperty::ToonTint => offset.toon_tint = value,
        MaterialProperty::EmissiveColor
        | MaterialProperty::ShadeColor
        | MaterialProperty::MatcapColor
        | MaterialProperty::RimColor => {}
    }
}

fn bound<'j>(
    joined: &'j Joined,
    binds: &'j [MorphBind],
) -> impl Iterator<Item = (&'j JoinedPart, usize, f32)> {
    let home = Scope::Owner(Owner::Body);
    binds.iter().filter_map(move |bind| {
        let morph = bind.morph.resolved(&home);
        let Scope::Part(place) = &morph.scope else {
            return None;
        };
        let part = joined.parts.iter().find(|part| part.place == *place)?;
        let morphs = &part.surface.source.morphs;
        let index = morphs.iter().position(|held| held.key == morph.key)?;
        Some((part, index, bind.weight))
    })
}

fn vertex_offsets(joined: &Joined, binds: &[MorphBind]) -> MorphTarget {
    let mut target = MorphTarget::default();
    for (part, index, weight) in bound(joined, binds) {
        let source = &part.surface.mesh.morph_targets[index];
        for (vertex, delta) in source.vertices.iter().zip(&source.positions) {
            if *delta != Vec3::ZERO {
                target.push(vertex + part.first, *delta * weight, None);
            }
        }
    }
    target.merge(Repeats::Sum);
    target
}

fn uv_offsets(joined: &Joined, binds: &[MorphBind]) -> Vec<PmxUvOffset> {
    let mut found: BTreeMap<u32, Vec4> = BTreeMap::new();
    for (part, index, weight) in bound(joined, binds) {
        let source = &part.surface.source;
        let Some(map) = source.uv_maps.first() else {
            continue;
        };
        let Some(deltas) = source.morphs[index].shape.uvs.get(&map.key) else {
            continue;
        };
        let moved: FxHashMap<_, _> = deltas
            .corners
            .iter()
            .copied()
            .zip(deltas.values.iter().copied())
            .collect();
        let ids = arranged_corners(source, &source.drawn_faces());
        let vertices = corner_vertices(&part.surface.mesh.polygons);
        let mut seen: FxHashSet<u32> = FxHashSet::default();
        for (id, &vertex) in ids.iter().zip(vertices) {
            if let Some(delta) = moved.get(id)
                && seen.insert(vertex)
            {
                *found.entry(part.first + vertex).or_insert(Vec4::ZERO) +=
                    Vec4::new(delta.x, -delta.y, 0.0, 0.0) * weight;
            }
        }
    }
    found
        .into_iter()
        .map(|(vertex, offset)| PmxUvOffset { vertex, offset })
        .collect()
}

#[derive(Default)]
struct Bodies {
    list: Vec<PmxRigidBody>,
    index: FxHashMap<ElementRef, usize>,
    joints: Vec<PmxJoint>,
    soft_bodies: Vec<PmxSoftBody>,
}

impl Scene<'_> {
    fn mmd_physics(&mut self, joined: &Joined, bones: &Bones, bodies: &mut Bodies) {
        let document = self.document;
        let places: Vec<PartRef> = self.resolved.parts.keys().cloned().collect();
        for place in &places {
            let Some(part) = document.part(place) else {
                continue;
            };
            let home = Scope::Part(place.clone());
            match &part.definition.targets.mmd {
                Some(mmd) => self.own_physics(&home, mmd, bones, bodies),
                None if !part.definition.swings.is_empty() => {
                    let swings = part.definition.swings.clone();
                    self.lose(format!(
                        "\"{}\" swings only about as before, on rigid bodies made for MMD",
                        part.definition.name
                    ));
                    self.made_physics(&home, &swings, bones, bodies);
                }
                None => {}
            }
        }
        for place in &places {
            let mmd = document
                .part(place)
                .and_then(|part| part.definition.targets.mmd.as_ref());
            let held = joined.parts.iter().find(|part| part.place == *place);
            if let (Some(mmd), Some(held)) = (mmd, held)
                && !mmd.soft_bodies.is_empty()
            {
                let surface = &held.surface;
                let vertices = vertices_by_point(&surface.source, &surface.vertex_points);
                for soft_body in &mmd.soft_bodies {
                    let made = soft_body_of(soft_body, held, &vertices, joined, &bodies.index);
                    bodies.soft_bodies.push(made);
                }
            }
        }
    }

    fn own_physics(&self, home: &Scope, mmd: &MmdPart, bones: &Bones, bodies: &mut Bodies) {
        for body in &mmd.bodies {
            let bone = body.bone.as_ref().map(|bone| bone.resolved(home));
            let moved = self
                .rig
                .follow(bone.as_ref().and_then(|bone| self.rig.index(bone)));
            let place = ElementRef {
                scope: home.clone(),
                key: body.key.clone(),
            };
            bodies.index.insert(place, bodies.list.len());
            bodies.list.push(rigid_body(
                body,
                bone.and_then(|bone| bones.index.get(&bone).copied()),
                moved,
            ));
        }
        for joint in &mmd.joints {
            let body = |body: &Option<ElementRef>| {
                body.as_ref()
                    .and_then(|body| bodies.index.get(&body.resolved(home)).copied())
            };
            let first = body(&joint.first);
            let bone = joint_bone(mmd, joint).and_then(|bone| self.rig.index(&bone.resolved(home)));
            let (position, rotation) =
                carried(self.rig.follow(bone), joint.position, joint.rotation);
            bodies.joints.push(PmxJoint {
                name: joint.name.clone(),
                english_name: joint.english_name.clone(),
                kind: match joint.kind {
                    MmdJointKind::Spring6Dof => PmxJointKind::Spring6Dof,
                    MmdJointKind::SixDof => PmxJointKind::SixDof,
                    MmdJointKind::PointToPoint => PmxJointKind::PointToPoint,
                    MmdJointKind::ConeTwist => PmxJointKind::ConeTwist,
                    MmdJointKind::Slider => PmxJointKind::Slider,
                    MmdJointKind::Hinge => PmxJointKind::Hinge,
                }
                .byte(),
                bodies: (first, body(&joint.second)),
                position,
                rotation,
                translation_limits: PmxLimits {
                    lower: joint.translation.lower,
                    upper: joint.translation.upper,
                },
                rotation_limits: PmxLimits {
                    lower: joint.turn.lower,
                    upper: joint.turn.upper,
                },
                translation_spring: joint.translation_spring,
                rotation_spring: joint.turn_spring,
            });
        }
    }

    fn made_physics(
        &self,
        home: &Scope,
        swings: &[rikka_rk3d::Swing],
        bones: &Bones,
        bodies: &mut Bodies,
    ) {
        for swing in swings {
            let mut held: FxHashMap<usize, usize> = FxHashMap::default();
            for joint in &swing.joints {
                let Some(index) = self.rig.index(&joint.bone.resolved(home)) else {
                    continue;
                };
                let place = |index: usize| bones.index.get(self.rig.place(index)).copied();
                let start = self.rig.position(index);
                let end = match self.rig.children(index).next() {
                    Some(child) => self.rig.position(child),
                    None => {
                        let tail = self.rig.bone(index).tail.unwrap_or(Vec3::Y * -SHORTEST);
                        start + self.rig.axes(index) * tail
                    }
                };
                let length = start.distance(end).max(SHORTEST);
                let radius = joint.radius.unwrap_or(swing.radius).max(THINNEST);
                let along = (end - start).normalize_or(Vec3::NEG_Y);
                let rotation = Quat::from_rotation_arc(Vec3::Y, along);
                let name = self.rig.bone(index).name.clone();
                let anchor = self.rig.parent(index).map(|parent| {
                    *held.entry(parent).or_insert_with(|| {
                        bodies.list.push(PmxRigidBody {
                            name: format!("{name}+"),
                            bone: place(parent),
                            position: self.rig.position(parent),
                            size: Vec3::splat(radius),
                            ..made_body(PmxPhysics::Static)
                        });
                        bodies.list.len() - 1
                    })
                });
                bodies.list.push(PmxRigidBody {
                    name: name.clone(),
                    bone: place(index),
                    shape: PmxShape::Capsule,
                    size: Vec3::new(radius, (length - 2.0 * radius).max(0.0), 0.0),
                    position: (start + end) / 2.0,
                    rotation,
                    ..made_body(PmxPhysics::Dynamic)
                });
                let own = bodies.list.len() - 1;
                held.insert(index, own);
                bodies.joints.push(PmxJoint {
                    name,
                    english_name: String::new(),
                    kind: PmxJointKind::Spring6Dof.byte(),
                    bodies: (anchor, Some(own)),
                    position: start,
                    rotation,
                    translation_limits: PmxLimits::default(),
                    rotation_limits: PmxLimits {
                        lower: Vec3::splat(-WIDEST_TURN),
                        upper: Vec3::splat(WIDEST_TURN),
                    },
                    translation_spring: Vec3::ZERO,
                    rotation_spring: Vec3::splat(TURN_SPRING),
                });
            }
        }
    }
}

const SHORTEST: f32 = 0.02;
const THINNEST: f32 = 0.005;
const WIDEST_TURN: f32 = 0.35;
const TURN_SPRING: f32 = 5.0;
const SWINGING_GROUP: u8 = 3;

fn made_body(physics: PmxPhysics) -> PmxRigidBody {
    PmxRigidBody {
        name: String::new(),
        english_name: String::new(),
        bone: None,
        group: SWINGING_GROUP,
        collision_mask: !(1 << SWINGING_GROUP),
        shape: PmxShape::Sphere,
        size: Vec3::ZERO,
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        mass: 0.5,
        linear_damping: 0.9,
        angular_damping: 0.95,
        restitution: 0.0,
        friction: 0.5,
        physics,
    }
}

fn rigid_body(body: &MmdBody, bone: Option<usize>, moved: glam::Mat4) -> PmxRigidBody {
    let (position, rotation) = carried(moved, body.position, body.rotation);
    PmxRigidBody {
        name: body.name.clone(),
        english_name: body.english_name.clone(),
        bone,
        group: body.group,
        collision_mask: body.collision_mask,
        shape: match body.shape {
            MmdBodyShape::Sphere => PmxShape::Sphere,
            MmdBodyShape::Box => PmxShape::Box,
            MmdBodyShape::Capsule => PmxShape::Capsule,
        },
        size: body.size,
        position,
        rotation,
        mass: body.mass,
        linear_damping: body.linear_damping,
        angular_damping: body.angular_damping,
        restitution: body.restitution,
        friction: body.friction,
        physics: match body.dynamics {
            MmdDynamics::Static => PmxPhysics::Static,
            MmdDynamics::Dynamic => PmxPhysics::Dynamic,
            MmdDynamics::DynamicOnBone => PmxPhysics::DynamicOnBone,
        },
    }
}

fn soft_body_of(
    source: &MmdSoftBody,
    part: &JoinedPart,
    vertices: &FxHashMap<u32, Vec<u32>>,
    joined: &Joined,
    bodies: &FxHashMap<ElementRef, usize>,
) -> PmxSoftBody {
    let home = Scope::Part(part.place.clone());
    let vertices_of = |id: u32| {
        let held = vertices.get(&id).into_iter().flatten();
        held.map(|vertex| part.first + vertex)
    };
    let (config, cluster) = (&source.config, &source.cluster);
    let mut flags = PmxSoftBodyFlags::default();
    flags.set(PmxSoftBodyFlags::BENDING_LINKS, source.bending_links);
    flags.set(PmxSoftBodyFlags::CLUSTERS, source.clusters);
    flags.set(PmxSoftBodyFlags::LINK_CROSSING, source.link_crossing);
    PmxSoftBody {
        name: source.name.clone(),
        english_name: source.english_name.clone(),
        shape: match source.shape {
            MmdSoftBodyShape::TriMesh => PmxSoftBodyShape::TriMesh,
            MmdSoftBodyShape::Rope => PmxSoftBodyShape::Rope,
        },
        material: source.material.as_ref().and_then(|slot| {
            joined
                .runs
                .iter()
                .position(|(place, held)| *place == part.place && held == slot)
        }),
        group: source.group,
        collision_mask: source.collision_mask,
        flags,
        bending_distance: source.bending_distance,
        cluster_count: source.cluster_count,
        total_mass: source.mass,
        collision_margin: source.margin,
        aero_model: match source.aero_model {
            MmdAeroModel::VertexPoint => PmxAeroModel::VertexPoint,
            MmdAeroModel::VertexTwoSided => PmxAeroModel::VertexTwoSided,
            MmdAeroModel::VertexOneSided => PmxAeroModel::VertexOneSided,
            MmdAeroModel::FaceTwoSided => PmxAeroModel::FaceTwoSided,
            MmdAeroModel::FaceOneSided => PmxAeroModel::FaceOneSided,
        },
        config: PmxSoftBodyConfig {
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
        cluster: PmxClusterConfig {
            soft_rigid_hardness: cluster.soft_rigid_hardness,
            soft_kinetic_hardness: cluster.soft_kinetic_hardness,
            soft_soft_hardness: cluster.soft_soft_hardness,
            soft_rigid_impulse_split: cluster.soft_rigid_impulse_split,
            soft_kinetic_impulse_split: cluster.soft_kinetic_impulse_split,
            soft_soft_impulse_split: cluster.soft_soft_impulse_split,
        },
        iterations: PmxSoftBodyIterations {
            velocity: source.iterations.velocity,
            position: source.iterations.position,
            drift: source.iterations.drift,
            cluster: source.iterations.cluster,
        },
        material_stiffness: PmxSoftBodyMaterial {
            linear_stiffness: source.stiffness.linear,
            area_stiffness: source.stiffness.area,
            volume_stiffness: source.stiffness.volume,
        },
        anchors: source
            .anchors
            .iter()
            .filter_map(|anchor| {
                let body = *bodies.get(&anchor.body.resolved(&home))?;
                let vertex = vertices_of(anchor.point).next()?;
                Some(PmxAnchor {
                    body,
                    vertex,
                    near_mode: anchor.near,
                })
            })
            .collect(),
        pins: source.pins.iter().flat_map(|&id| vertices_of(id)).collect(),
    }
}

pub(crate) fn panel_of(expression: &Expression) -> Option<PmxPanel> {
    expression.roles.iter().find_map(|role| match role {
        Role::Mmd { panel } => Some(match panel {
            MmdPanel::Eyebrow => PmxPanel::Eyebrow,
            MmdPanel::Eye => PmxPanel::Eye,
            MmdPanel::Mouth => PmxPanel::Mouth,
            MmdPanel::Other => PmxPanel::Other,
            MmdPanel::Hidden => PmxPanel::Hidden,
        }),
        _ => None,
    })
}
