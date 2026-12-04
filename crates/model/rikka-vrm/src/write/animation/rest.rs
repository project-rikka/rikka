use rikka_model_core::glam::{Mat3, Quat, Vec3};
use rikka_model_core::{HumanBone, Humanoid, Model, NodeId, Side, Transform};

const UNANIMATED: [HumanBone; 2] = [HumanBone::LeftEye, HumanBone::RightEye];

const SHORTEST: f32 = 1e-6;

const SKEW: f32 = 0.05;

const CONTINUES: f32 = 0.5;

const MIRROR: Vec3 = Vec3::new(-1.0, 1.0, 1.0);

const KNUCKLES: [HumanBone; 3] = [
    HumanBone::LeftIndexProximal,
    HumanBone::LeftRingProximal,
    HumanBone::LeftLittleProximal,
];

const RADIAL: [HumanBone; 3] = [
    HumanBone::LeftIndexProximal,
    HumanBone::LeftMiddleProximal,
    HumanBone::LeftRingProximal,
];

const ULNAR: [HumanBone; 3] = [
    HumanBone::LeftLittleProximal,
    HumanBone::LeftRingProximal,
    HumanBone::LeftMiddleProximal,
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Bone {
    pub bone: HumanBone,
    pub node: NodeId,
    pub parent: Option<usize>,
    pub position: Vec3,
    pub rotation: Quat,
}

impl Bone {
    pub(super) fn offset(&self, bones: &[Bone]) -> Vec3 {
        match self.parent {
            Some(parent) => self.position - bones[parent].position,
            None => self.position,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Skeleton {
    pub bones: Vec<Bone>,
    pub facing: Quat,
}

impl Skeleton {
    pub(super) fn t_pose(model: &Model, humanoid: &Humanoid, forward: Vec3) -> Self {
        let facing = facing(forward);
        let source = Source::new(model, humanoid, facing);
        let mut slots: Vec<Option<usize>> = vec![None; HumanBone::ALL.len()];
        let mut bones: Vec<Bone> = Vec::new();
        let mut turns: Vec<Quat> = Vec::new();
        for &bone in HumanBone::ALL {
            if UNANIMATED.contains(&bone) {
                continue;
            }
            let Some(node) = humanoid.bone(bone) else {
                continue;
            };
            let parent = ancestor(bone, &slots);
            let placed = source.world[node.index()];
            let (position, inherited) = match parent {
                None => (placed.translation, Quat::IDENTITY),
                Some(parent) => {
                    let above = bones[parent];
                    let from = source.world[above.node.index()].translation;
                    (
                        above.position + turns[parent] * (placed.translation - from),
                        turns[parent],
                    )
                }
            };
            let turn = source.turn(bone, node, inherited);
            slots[bone.index()] = Some(bones.len());
            bones.push(Bone {
                bone,
                node,
                parent,
                position,
                rotation: (turn * placed.rotation).normalize(),
            });
            turns.push(turn);
        }
        Skeleton { bones, facing }
    }
}

#[derive(Clone, Copy)]
enum Rule {
    Kept,
    Aimed {
        toward: Toward,
        along: Vec3,
        roll: Roll,
    },
    Level,
}

impl Rule {
    fn of(bone: HumanBone) -> Self {
        use HumanBone::*;
        let palm = |toward: Toward| Rule::Aimed {
            toward,
            along: Vec3::X,
            roll: Roll::Palm,
        };
        let arm = |child: HumanBone| palm(Toward::Bone(child));
        let thumb = |toward: Toward| Rule::Aimed {
            toward,
            along: Vec3::new(1.0, 0.0, 1.0).normalize(),
            roll: Roll::Palm,
        };
        let leg = |child: HumanBone| Rule::Aimed {
            toward: Toward::Bone(child),
            along: Vec3::NEG_Y,
            roll: Roll::Stride,
        };
        match bone {
            LeftUpperArm => arm(LeftLowerArm),
            LeftLowerArm => arm(LeftHand),
            LeftHand => palm(Toward::Knuckles),
            LeftThumbMetacarpal => thumb(Toward::Bone(LeftThumbProximal)),
            LeftThumbProximal => thumb(Toward::Bone(LeftThumbDistal)),
            LeftThumbDistal => thumb(Toward::Tip),
            LeftIndexProximal => arm(LeftIndexIntermediate),
            LeftIndexIntermediate => arm(LeftIndexDistal),
            LeftMiddleProximal => arm(LeftMiddleIntermediate),
            LeftMiddleIntermediate => arm(LeftMiddleDistal),
            LeftRingProximal => arm(LeftRingIntermediate),
            LeftRingIntermediate => arm(LeftRingDistal),
            LeftLittleProximal => arm(LeftLittleIntermediate),
            LeftLittleIntermediate => arm(LeftLittleDistal),
            LeftIndexDistal | LeftMiddleDistal | LeftRingDistal | LeftLittleDistal => {
                palm(Toward::Tip)
            }
            LeftUpperLeg => leg(LeftLowerLeg),
            LeftLowerLeg => leg(LeftFoot),
            LeftFoot | LeftToes => Rule::Level,
            _ if bone.side() == Side::Right => Rule::of(bone.mirrored()).mirrored(),
            _ => Rule::Kept,
        }
    }

    fn mirrored(self) -> Self {
        match self {
            Rule::Aimed {
                toward,
                along,
                roll,
            } => Rule::Aimed {
                toward: match toward {
                    Toward::Bone(bone) => Toward::Bone(bone.mirrored()),
                    other => other,
                },
                along: along * MIRROR,
                roll,
            },
            other => other,
        }
    }
}

#[derive(Clone, Copy)]
enum Toward {
    Bone(HumanBone),
    Knuckles,
    Tip,
}

#[derive(Clone, Copy)]
enum Roll {
    Palm,
    Stride,
}

struct Source<'a> {
    model: &'a Model,
    humanoid: &'a Humanoid,
    world: Vec<Transform>,
    joints: Vec<bool>,
}

impl<'a> Source<'a> {
    fn new(model: &'a Model, humanoid: &'a Humanoid, facing: Quat) -> Self {
        let world = model
            .world_transforms()
            .into_iter()
            .map(|matrix| {
                let transform = Transform::from_matrix(matrix);
                Transform {
                    translation: facing * transform.translation,
                    rotation: facing * transform.rotation,
                    scale: transform.scale,
                }
            })
            .collect();
        Self {
            model,
            humanoid,
            world,
            joints: joints(model),
        }
    }

    fn turn(&self, bone: HumanBone, node: NodeId, inherited: Quat) -> Quat {
        let side = bone.side();
        match Rule::of(bone) {
            Rule::Kept => inherited,
            Rule::Level => {
                let forward = match bone {
                    HumanBone::LeftToes | HumanBone::RightToes => self
                        .tip(bone, node)
                        .and_then(|tip| flat(tip - self.position(node)))
                        .or_else(|| self.stride(side)),
                    _ => self.stride(side),
                };
                forward.map_or(Quat::IDENTITY, facing)
            }
            Rule::Aimed {
                toward,
                along,
                roll,
            } => {
                let Some(aim) = self
                    .target(bone, node, toward)
                    .map(|target| target - self.position(node))
                    .filter(|aim| aim.length() > SHORTEST)
                else {
                    return inherited;
                };
                let reference = match roll {
                    Roll::Palm => self.back_of_hand(side).map(|back| (back, Vec3::Y)),
                    Roll::Stride => Some((self.stride(side).unwrap_or(Vec3::Z), Vec3::Z)),
                };
                reference
                    .and_then(|(up, upward)| frame(aim, up, along, upward))
                    .unwrap_or_else(|| {
                        Quat::from_rotation_arc((inherited * aim).normalize(), along) * inherited
                    })
            }
        }
    }

    fn position(&self, node: NodeId) -> Vec3 {
        self.world[node.index()].translation
    }

    fn bone(&self, side: Side, left: HumanBone) -> Option<Vec3> {
        let bone = match side {
            Side::Right => left.mirrored(),
            _ => left,
        };
        Some(self.position(self.humanoid.bone(bone)?))
    }

    fn target(&self, bone: HumanBone, node: NodeId, toward: Toward) -> Option<Vec3> {
        match toward {
            Toward::Bone(child) => match self.humanoid.bone(child) {
                Some(child) => Some(self.position(child)),
                None => self.tip(bone, node),
            },
            Toward::Tip => self.tip(bone, node),
            Toward::Knuckles => {
                let side = bone.side();
                self.bone(side, HumanBone::LeftMiddleProximal).or_else(|| {
                    let knuckles: Vec<Vec3> = KNUCKLES
                        .iter()
                        .filter_map(|&knuckle| self.bone(side, knuckle))
                        .collect();
                    match knuckles.is_empty() {
                        false => Some(knuckles.iter().sum::<Vec3>() / knuckles.len() as f32),
                        true => {
                            let wrist = self.position(node);
                            let elbow = self.bone(side, HumanBone::LeftLowerArm)?;
                            Some(2.0 * wrist - elbow)
                        }
                    }
                })
            }
        }
    }

    fn tip(&self, bone: HumanBone, node: NodeId) -> Option<Vec3> {
        let from = self.position(node);
        let above = std::iter::successors(bone.parent(), |bone| bone.parent())
            .find_map(|bone| self.humanoid.bone(bone))
            .or(self.model.node(node).parent)?;
        let along = (from - self.position(above)).try_normalize()?;
        let name = |child: NodeId| &self.model.node(child).name;
        self.model
            .node(node)
            .children
            .iter()
            .filter(|child| self.joints[child.index()])
            .filter_map(|&child| {
                let toward = (self.position(child) - from).try_normalize()?;
                let alignment = toward.dot(along);
                (alignment >= CONTINUES).then_some((alignment, child))
            })
            .max_by(|(one, first), (other, second)| {
                one.total_cmp(other)
                    .then_with(|| name(*second).cmp(name(*first)))
            })
            .map(|(_, child)| self.position(child))
    }

    fn back_of_hand(&self, side: Side) -> Option<Vec3> {
        let wrist = self.bone(side, HumanBone::LeftHand)?;
        let first = |fingers: [HumanBone; 3]| {
            fingers
                .into_iter()
                .find_map(|finger| Some((finger, self.bone(side, finger)?)))
        };
        let (radial, index) = first(RADIAL)?;
        let (ulnar, little) = first(ULNAR)?;
        if radial == ulnar {
            return None;
        }
        let (toward_index, toward_little) = (index - wrist, little - wrist);
        if toward_index.length() <= SHORTEST || toward_little.length() <= SHORTEST {
            return None;
        }
        let back = side.sign() * toward_index.normalize().cross(toward_little.normalize());
        (back.length() > SKEW).then(|| back.normalize())
    }

    fn stride(&self, side: Side) -> Option<Vec3> {
        let heel = self.bone(side, HumanBone::LeftFoot)?;
        let toes = self.bone(side, HumanBone::LeftToes)?;
        flat(toes - heel)
    }
}

fn joints(model: &Model) -> Vec<bool> {
    let mut joints = vec![model.skins.is_empty(); model.nodes.len()];
    for joint in model.skins.iter().flat_map(|skin| &skin.joints) {
        joints[joint.index()] = true;
    }
    for (joint, node) in joints.iter_mut().zip(&model.nodes) {
        *joint &= node.mesh.is_none() && node.camera.is_none() && node.light.is_none();
    }
    joints
}

fn flat(direction: Vec3) -> Option<Vec3> {
    let level = Vec3::new(direction.x, 0.0, direction.z);
    (level.length() > SKEW * direction.length()).then(|| level.normalize())
}

fn frame(aim: Vec3, up: Vec3, along: Vec3, upward: Vec3) -> Option<Quat> {
    let basis = |aim: Vec3, up: Vec3| {
        let aim = aim.normalize();
        let side = aim.cross(up.normalize());
        (side.length() > SKEW).then(|| {
            let side = side.normalize();
            Mat3::from_cols(aim, side.cross(aim), side)
        })
    };
    let source = basis(aim, up)?;
    let target = basis(along, upward)?;
    Some(Quat::from_mat3(&(target * source.transpose())).normalize())
}

fn facing(forward: Vec3) -> Quat {
    let flat = Vec3::new(forward.x, 0.0, forward.z);
    match flat.length_squared() > SHORTEST {
        true => Quat::from_rotation_y(-flat.x.atan2(flat.z)),
        false => Quat::IDENTITY,
    }
}

fn ancestor(bone: HumanBone, slots: &[Option<usize>]) -> Option<usize> {
    let mut above = bone.parent();
    while let Some(candidate) = above {
        if let Some(slot) = slots[candidate.index()] {
            return Some(slot);
        }
        above = candidate.parent();
    }
    None
}
