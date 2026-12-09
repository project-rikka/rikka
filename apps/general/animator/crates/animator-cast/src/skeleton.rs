use animator_body::Body;
use animator_motion::Part;
use animator_sheet::BoneDisplay;
use rikka_model::glam::{Mat4, Quat, Vec3};
use rikka_model::humanoid::Anatomy;
use rikka_model::mmd::{Pmx, PmxBoneFlags};
use rikka_model::{Instance, Model, NodeId};
use rustc_hash::FxHashSet;

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    pub node: NodeId,
    pub parent: Option<usize>,
    pub rest: Vec3,
    pub rest_rotation: Quat,
    pub turns: bool,
    pub moves: bool,
    pub reaches: bool,
    pub shown: bool,
    pub driven: bool,
    pub fixed_axis: Option<Vec3>,
    pub outside_parented: bool,
    pub parents_others: bool,
}

impl Bone {
    pub fn editable(&self) -> bool {
        self.shown && !self.driven
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    bones: Vec<Bone>,
    driven: FxHashSet<String>,
    display: BoneDisplay,
    rest_worlds: Vec<Mat4>,
    parents: Vec<Option<NodeId>>,
    roots: Vec<NodeId>,
}

impl Skeleton {
    pub fn new(model: &Model, anatomy: &Anatomy, body: Option<&Body>) -> Self {
        let driven_by = |node: NodeId| body.is_some_and(|body| body.mapping().is_driven(node));
        let (bones, display) = match model.extensions.get::<Pmx>() {
            Some(pmx) => (
                pmx_bones(model, pmx, &driven_by),
                BoneDisplay::from_pmx(pmx),
            ),
            None => {
                let bones = joint_bones(model, &driven_by);
                let display = BoneDisplay::by_region(bones.iter().map(|bone| {
                    let part = anatomy.region(bone.node).map_or(Part::Root, Part::holding);
                    (bone.name.clone(), part)
                }));
                (bones, display)
            }
        };
        let driven = bones
            .iter()
            .filter(|bone| bone.driven)
            .map(|bone| bone.name.clone())
            .collect();
        Self {
            bones,
            driven,
            display,
            rest_worlds: model.world_transforms(),
            parents: model.nodes.iter().map(|node| node.parent).collect(),
            roots: (0..model.nodes.len() as u32)
                .map(NodeId)
                .filter(|node| model.node(*node).parent.is_none())
                .collect(),
        }
    }

    pub fn bones(&self) -> &[Bone] {
        &self.bones
    }

    pub fn bone(&self, index: usize) -> Option<&Bone> {
        self.bones.get(index)
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name == name)
    }

    pub fn named(&self, name: &str) -> Option<&Bone> {
        self.bone(self.find(name)?)
    }

    pub fn world_of(&self, instance: &Instance, bone: &str) -> Option<Mat4> {
        Some(instance.world(self.named(bone)?.node))
    }

    pub fn frame_of(&self, instance: &Instance, bone: &str) -> Option<Mat4> {
        let node = self.named(bone)?.node;
        Some(self.frame_from(node, instance.world(node)))
    }

    pub fn frame_from(&self, node: NodeId, world: Mat4) -> Mat4 {
        let (_, turned, at) = world.to_scale_rotation_translation();
        let (_, rest, _) = self.rest_world(node).to_scale_rotation_translation();
        Mat4::from_rotation_translation((turned * rest.inverse()).normalize(), at)
    }

    pub fn rest_frame_of(&self, bone: &str) -> Option<Mat4> {
        let node = self.named(bone)?.node;
        Some(Mat4::from_translation(
            self.rest_world(node).w_axis.truncate(),
        ))
    }

    pub fn rest_world(&self, node: NodeId) -> Mat4 {
        self.rest_worlds
            .get(node.index())
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }

    pub fn rest_parent_world(&self, node: NodeId) -> Mat4 {
        self.parents
            .get(node.index())
            .copied()
            .flatten()
            .map_or(Mat4::IDENTITY, |parent| self.rest_world(parent))
    }

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    pub fn holds_below(&self, ancestor: NodeId, node: NodeId) -> bool {
        let mut cursor = Some(node);
        while let Some(current) = cursor {
            if current == ancestor {
                return true;
            }
            cursor = self.parents.get(current.index()).copied().flatten();
        }
        false
    }

    pub fn outside_parented(&self) -> impl Iterator<Item = &Bone> {
        self.bones.iter().filter(|bone| bone.outside_parented)
    }

    pub fn parenting(&self) -> impl Iterator<Item = &Bone> {
        self.bones.iter().filter(|bone| bone.parents_others)
    }

    pub fn is_driven(&self, name: &str) -> bool {
        self.driven.contains(name)
    }

    pub fn display(&self) -> &BoneDisplay {
        &self.display
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Turning,
    Moving,
    Reaching,
    Hidden,
    Reached,
    Fixed,
}

fn mmd_kinds(pmx: &Pmx) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = pmx
        .bones
        .iter()
        .map(|bone| {
            let has = |flag| bone.flags.has(flag);
            if !has(PmxBoneFlags::VISIBLE) {
                Kind::Hidden
            } else if has(PmxBoneFlags::FIXED_AXIS) {
                Kind::Fixed
            } else if has(PmxBoneFlags::TRANSLATABLE) {
                Kind::Moving
            } else {
                Kind::Turning
            }
        })
        .collect();
    for (index, bone) in pmx.bones.iter().enumerate() {
        if let Some(ik) = &bone.ik {
            kinds[index] = Kind::Reaching;
            if let Some(target) = kinds.get_mut(ik.target) {
                *target = Kind::Reached;
            }
        }
    }
    kinds
}

fn pmx_bones(model: &Model, pmx: &Pmx, driven_by: &dyn Fn(NodeId) -> bool) -> Vec<Bone> {
    let kinds = mmd_kinds(pmx);
    pmx.bones
        .iter()
        .zip(kinds)
        .map(|(bone, kind)| {
            let has = |flag| bone.flags.has(flag);
            Bone {
                name: bone.name.clone(),
                node: bone.node,
                parent: bone.parent,
                rest: model
                    .nodes
                    .get(bone.node.index())
                    .map_or(Vec3::ZERO, |node| node.transform.translation),
                rest_rotation: Quat::IDENTITY,
                turns: has(PmxBoneFlags::ROTATABLE),
                moves: has(PmxBoneFlags::TRANSLATABLE),
                reaches: has(PmxBoneFlags::IK),
                shown: has(PmxBoneFlags::VISIBLE) && has(PmxBoneFlags::OPERABLE),
                driven: driven_by(bone.node),
                fixed_axis: bone.fixed_axis.filter(|_| has(PmxBoneFlags::FIXED_AXIS)),
                outside_parented: matches!(kind, Kind::Moving | Kind::Reaching),
                parents_others: kind != Kind::Hidden,
            }
        })
        .collect()
}

fn joint_bones(model: &Model, driven_by: &dyn Fn(NodeId) -> bool) -> Vec<Bone> {
    let mut jointed = vec![false; model.nodes.len()];
    for joint in model.skins.iter().flat_map(|skin| &skin.joints) {
        let mut cursor = Some(*joint);
        while let Some(node) =
            cursor.filter(|node| !jointed[node.index()] && model.node(*node).mesh.is_none())
        {
            jointed[node.index()] = true;
            cursor = model.node(node).parent;
        }
    }
    let order: Vec<NodeId> = model
        .order()
        .into_iter()
        .filter(|node| jointed[node.index()])
        .collect();
    let mut placed = vec![None; model.nodes.len()];
    for (index, node) in order.iter().enumerate() {
        placed[node.index()] = Some(index);
    }
    let index_of = |node: NodeId| placed[node.index()];
    order
        .iter()
        .map(|node| {
            let parent = model.node(*node).parent.and_then(index_of);
            Bone {
                name: model.node(*node).name.clone(),
                node: *node,
                parent,
                rest: model.node(*node).transform.translation,
                rest_rotation: model.node(*node).transform.rotation,
                turns: true,
                moves: parent.is_none(),
                reaches: false,
                shown: true,
                driven: driven_by(*node),
                fixed_axis: None,
                outside_parented: parent.is_none(),
                parents_others: true,
            }
        })
        .collect()
}
