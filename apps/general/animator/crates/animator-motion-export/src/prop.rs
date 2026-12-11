use animator_prop::Holder;
use rikka_model::glam::Mat4;
use rikka_model::{Animation, Model, Node, NodeId, Transform, Warning};

use crate::channels::{ANIMATION, is_silent, transform_channels, visibility_channel};
use crate::company::{Company, last_anchored_frame};
use crate::figure::{Baked, clip, posed, skeleton_of};
use crate::performance::Performance;
use crate::source::{FigureSource, PropSource};

pub(crate) struct Placements {
    pub(crate) worlds: Vec<Mat4>,
    pub(crate) locals: Vec<Transform>,
    pub(crate) anchors: Vec<Option<Holder>>,
    pub(crate) visible: Vec<bool>,
}

impl Placements {
    pub(crate) fn of(
        prop: &PropSource,
        items: &[PropSource],
        company: &Company<'_>,
        performance: &Performance,
        frames: usize,
    ) -> Self {
        let mut placements = Self {
            worlds: Vec::with_capacity(frames),
            locals: Vec::with_capacity(frames),
            anchors: Vec::with_capacity(frames),
            visible: Vec::with_capacity(frames),
        };
        for frame in 0..frames {
            let at = frame as f32;
            let levels = prop.motion.levels_at(at);
            let anchor = prop
                .kind
                .attaches()
                .then(|| prop.motion.anchor_at(at).cloned())
                .flatten();
            let parent = anchor
                .as_ref()
                .and_then(|anchor| holder_world(anchor, items, company, frame, items.len()))
                .unwrap_or(Mat4::IDENTITY);
            let local = levels.transform();
            placements.worlds.push(parent * local);
            placements.locals.push(Transform::from_matrix(local));
            placements.anchors.push(anchor);
            let shown = performance.visible[frame.min(performance.visible.len() - 1)];
            placements.visible.push(levels.visible && shown);
        }
        placements
    }

    pub(crate) fn world_transforms(&self) -> Vec<Transform> {
        self.worlds
            .iter()
            .map(|world| Transform::from_matrix(*world))
            .collect()
    }

    pub(crate) fn held_anchor(&self) -> Option<&Holder> {
        let first = self.anchors.first()?.as_ref()?;
        self.anchors
            .iter()
            .all(|anchor| anchor.as_ref() == Some(first))
            .then_some(first)
    }
}

fn holder_world(
    holder: &Holder,
    items: &[PropSource],
    company: &Company<'_>,
    frame: usize,
    depth: usize,
) -> Option<Mat4> {
    match holder {
        Holder::Figure(anchor) => company.locate(&anchor.figure, &anchor.bone, frame),
        Holder::Item(anchor) => {
            let item = items
                .iter()
                .find(|item| item.kind.attaches() && item.name == anchor.item)?;
            let at = frame as f32;
            let parent = item
                .motion
                .anchor_at(at)
                .filter(|_| depth > 0)
                .and_then(|held| holder_world(held, items, company, frame, depth - 1))
                .unwrap_or(Mat4::IDENTITY);
            let world = parent * item.motion.levels_at(at).transform();
            let bone = anchor
                .bone
                .as_deref()
                .and_then(|bone| item.model.find_node(bone))
                .map_or(Mat4::IDENTITY, |node| {
                    item.model.world_transforms()[node.index()]
                });
            Some(world * bone)
        }
    }
}

fn holders(prop: &PropSource) -> impl Iterator<Item = &Holder> {
    prop.motion.anchor.iter().chain(
        prop.motion
            .anchors()
            .keys(&())
            .iter()
            .filter_map(|key| key.anchor.as_ref()),
    )
}

fn lineage<'a>(prop: &'a PropSource, items: &'a [PropSource]) -> Vec<&'a PropSource> {
    let mut reached = vec![prop];
    let mut at = 0;
    while let Some(held) = reached.get(at).copied() {
        for name in holders(held).filter_map(Holder::item_name) {
            let found = items
                .iter()
                .find(|item| item.kind.attaches() && item.name == name);
            if let Some(item) =
                found.filter(|item| !reached.iter().any(|seen| std::ptr::eq(*seen, *item)))
            {
                reached.push(item);
            }
        }
        at += 1;
    }
    reached
}

pub(crate) fn anchor_figures(prop: &PropSource, items: &[PropSource]) -> Vec<String> {
    if !prop.kind.attaches() {
        return Vec::new();
    }
    let mut names: Vec<String> = lineage(prop, items)
        .into_iter()
        .flat_map(holders)
        .filter_map(|holder| match holder {
            Holder::Figure(anchor) => Some(anchor.figure.clone()),
            Holder::Item(_) => None,
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

pub(crate) fn is_moving(prop: &PropSource) -> bool {
    !prop.take.is_still()
        || !prop.motion.tracks().is_empty()
        || !prop.motion.anchors().is_empty()
        || (prop.kind.attaches() && prop.motion.anchor.is_some())
}

pub(crate) fn wrapped(
    prop: &PropSource,
    performance: &Performance,
    placement: &[Transform],
    visible: &[bool],
    meshes: bool,
) -> Baked {
    let Baked {
        model: part,
        warnings,
    } = posed(&prop.name, &prop.model, performance, meshes);
    let mut model = Model::default();
    let rest = placement.first().copied().unwrap_or(Transform::IDENTITY);
    let always_hidden = visible.iter().all(|shown| !shown);
    model.nodes.push(
        Node::new(prop.name.clone())
            .transform(rest)
            .hidden(always_hidden && !visible.is_empty()),
    );
    model.roots.push(NodeId(0));
    model.animations.push(Animation::new(prop.name.clone()));
    model.adopt(part, Some(NodeId(0)), ANIMATION);
    model.animations[ANIMATION.index()]
        .channels
        .extend(transform_channels(NodeId(0), placement, rest));
    model
        .property_channels
        .extend(visibility_channel(NodeId(0), visible));
    Baked { model, warnings }
}

pub(crate) fn rooted(prop: &PropSource, performance: &Performance, worlds: &[Mat4]) -> Baked {
    let source = &prop.model;
    let mut model = skeleton_of(source);
    let mut animation = clip(&prop.name, source, performance, &source.roots);
    for root in &source.roots {
        let samples: Vec<Transform> = performance
            .finals
            .iter()
            .enumerate()
            .map(|(frame, locals)| {
                let world = worlds[frame.min(worlds.len() - 1)];
                Transform::from_matrix(world * locals[root.index()].to_matrix())
            })
            .collect();
        let rest = source.node(*root).transform;
        animation
            .channels
            .extend(transform_channels(*root, &samples, rest));
    }
    let mut warnings = Vec::new();
    let morphing = (0..performance.morph_nodes.len())
        .any(|at| !is_silent(&Performance::column(&performance.weights, at)));
    if morphing {
        warnings.push(Warning::Unsupported(
            "this format holds only the skeleton, so morph motion is left out".to_owned(),
        ));
    }
    model.animations.push(animation);
    Baked { model, warnings }
}

pub(crate) fn frames(prop: &PropSource, items: &[PropSource], figures: &[FigureSource]) -> usize {
    let figure_end = last_anchored_frame(figures, &anchor_figures(prop, items));
    let item_end = lineage(prop, items)
        .into_iter()
        .map(PropSource::last_frame)
        .max()
        .unwrap_or(0);
    item_end.max(figure_end) as usize + 1
}
