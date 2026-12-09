use animator_prop::Anchor;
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
    pub(crate) anchors: Vec<Option<Anchor>>,
    pub(crate) visible: Vec<bool>,
}

impl Placements {
    pub(crate) fn of(
        prop: &PropSource,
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
                .and_then(|anchor| company.locate(&anchor.figure, &anchor.bone, frame))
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

    pub(crate) fn held_anchor(&self) -> Option<&Anchor> {
        let first = self.anchors.first()?.as_ref()?;
        self.anchors
            .iter()
            .all(|anchor| anchor.as_ref() == Some(first))
            .then_some(first)
    }
}

pub(crate) fn anchor_figures(prop: &PropSource) -> Vec<String> {
    let mut names: Vec<String> = prop
        .motion
        .anchor
        .iter()
        .chain(
            prop.motion
                .anchors()
                .keys(&())
                .iter()
                .filter_map(|key| key.anchor.as_ref()),
        )
        .map(|anchor| anchor.figure.clone())
        .collect();
    names.sort();
    names.dedup();
    match prop.kind.attaches() {
        true => names,
        false => Vec::new(),
    }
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

pub(crate) fn frames(prop: &PropSource, figures: &[FigureSource]) -> usize {
    let figure_end = last_anchored_frame(figures, &anchor_figures(prop));
    prop.last_frame().max(figure_end) as usize + 1
}
