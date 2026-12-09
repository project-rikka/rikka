use animator_motion::{OutsideParent, ParentSubject, Take};
use animator_prop::Anchor;
use rikka_model::glam::Mat4;
use rikka_model::{Instance, NodeId};

use crate::skeleton::Skeleton;

#[derive(Debug)]
pub struct Poser<'a> {
    pub name: &'a str,
    pub skeleton: &'a Skeleton,
    pub take: Option<&'a Take>,
    pub instance: &'a mut Instance,
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Carrier {
    Ground,
    Bone(Anchor),
}

#[derive(Clone, Debug, PartialEq)]
struct Link {
    node: NodeId,
    carrier: Carrier,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Links {
    root: Option<Anchor>,
    bones: Vec<Link>,
}

impl Links {
    fn of(skeleton: &Skeleton, take: Option<&Take>, frame: f32) -> Self {
        let Some(take) = take else {
            return Self::default();
        };
        let mut links = Self::default();
        for (subject, parent) in take.outside_parents_at(frame) {
            match (subject, parent) {
                (ParentSubject::Root, OutsideParent::Bone(anchor)) => {
                    links.root = Some(anchor.clone());
                }
                (ParentSubject::Root, _) => {}
                (ParentSubject::Bone(name), parent) => {
                    let Some(bone) = skeleton.named(name) else {
                        continue;
                    };
                    let carrier = match parent {
                        OutsideParent::Unset => continue,
                        OutsideParent::Ground => Carrier::Ground,
                        OutsideParent::Bone(anchor) => Carrier::Bone(anchor.clone()),
                    };
                    links.bones.push(Link {
                        node: bone.node,
                        carrier,
                    });
                }
            }
        }
        links
    }

    fn is_empty(&self) -> bool {
        self.root.is_none() && self.bones.is_empty()
    }

    fn anchors(&self) -> impl Iterator<Item = &Anchor> {
        self.root
            .iter()
            .chain(self.bones.iter().filter_map(|link| match &link.carrier {
                Carrier::Bone(anchor) => Some(anchor),
                Carrier::Ground => None,
            }))
    }
}

pub fn settle(posers: &mut [Poser<'_>], frame: f32) {
    let links: Vec<Links> = posers
        .iter()
        .map(|poser| Links::of(poser.skeleton, poser.take, frame))
        .collect();
    for at in order(posers, &links) {
        if !posers[at].moved && links[at].is_empty() {
            continue;
        }
        let own = posers[at].name;
        let carried: Vec<(NodeId, Mat4)> = replacements(&posers[at], &links[at], |anchor| {
            match anchor.figure == own {
                true => None,
                false => frame_in(posers, anchor),
            }
        });
        let poser = &mut posers[at];
        let pose = poser.instance.pose_mut();
        pose.clear_parent_worlds();
        for (node, world) in carried {
            pose.set_parent_world(node, Some(world));
        }
        poser.instance.refresh();
        let carries_itself = links[at].anchors().any(|anchor| anchor.figure == own);
        if carries_itself {
            let skeleton = poser.skeleton;
            let instance = &*poser.instance;
            let carried = replacements(poser, &links[at], |anchor| match anchor.figure == own {
                true => skeleton.frame_of(instance, &anchor.bone),
                false => None,
            });
            let pose = poser.instance.pose_mut();
            for (node, world) in carried {
                pose.set_parent_world(node, Some(world));
            }
            poser.instance.refresh();
        }
    }
}

pub fn frame_in(posers: &[Poser<'_>], anchor: &Anchor) -> Option<Mat4> {
    let poser = posers.iter().find(|poser| poser.name == anchor.figure)?;
    poser.skeleton.frame_of(poser.instance, &anchor.bone)
}

pub fn carried_world(
    skeleton: &Skeleton,
    node: NodeId,
    parent: &OutsideParent,
    carrier: Option<Mat4>,
) -> Option<Mat4> {
    match parent {
        OutsideParent::Unset => None,
        OutsideParent::Ground => Some(skeleton.rest_parent_world(node)),
        OutsideParent::Bone(_) => carrier.map(|frame| bone_carried(skeleton, node, frame)),
    }
}

fn bone_carried(skeleton: &Skeleton, node: NodeId, frame: Mat4) -> Mat4 {
    let rest = skeleton.rest_world(node).w_axis.truncate();
    frame * Mat4::from_translation(-rest) * skeleton.rest_parent_world(node)
}

fn replacements(
    poser: &Poser<'_>,
    links: &Links,
    locate: impl Fn(&Anchor) -> Option<Mat4>,
) -> Vec<(NodeId, Mat4)> {
    let skeleton = poser.skeleton;
    let mut carried: Vec<(NodeId, Mat4)> = links
        .bones
        .iter()
        .filter_map(|link| {
            let world = match &link.carrier {
                Carrier::Ground => skeleton.rest_parent_world(link.node),
                Carrier::Bone(anchor) => bone_carried(skeleton, link.node, locate(anchor)?),
            };
            Some((link.node, world))
        })
        .collect();
    if let Some(frame) = links.root.as_ref().and_then(&locate) {
        let own: Vec<NodeId> = links.bones.iter().map(|link| link.node).collect();
        carried.extend(
            skeleton
                .roots()
                .iter()
                .filter(|root| !own.contains(root))
                .map(|root| (*root, frame)),
        );
    }
    carried
}

fn order(posers: &[Poser<'_>], links: &[Links]) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Open,
        Walking,
        Done,
    }

    let index_of = |name: &str| posers.iter().position(|poser| poser.name == name);
    let depends: Vec<Vec<usize>> = links
        .iter()
        .enumerate()
        .map(|(at, links)| {
            let mut needed: Vec<usize> = links
                .anchors()
                .filter_map(|anchor| index_of(&anchor.figure))
                .filter(|needed| *needed != at)
                .collect();
            needed.sort_unstable();
            needed.dedup();
            needed
        })
        .collect();
    let mut marks = vec![Mark::Open; posers.len()];
    let mut order = Vec::with_capacity(posers.len());
    for start in 0..posers.len() {
        let mut stack = vec![(start, false)];
        while let Some((at, revisited)) = stack.pop() {
            match (marks[at], revisited) {
                (Mark::Done, _) | (Mark::Walking, false) => continue,
                (_, true) => {
                    marks[at] = Mark::Done;
                    order.push(at);
                    continue;
                }
                (Mark::Open, false) => marks[at] = Mark::Walking,
            }
            stack.push((at, true));
            for needed in depends[at].iter().rev() {
                if marks[*needed] == Mark::Open {
                    stack.push((*needed, false));
                }
            }
        }
    }
    order
}
