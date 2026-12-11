use rikka_model::{Animation, Channel, Curve, Model, Node, NodeId, Track};

use animator_prop::Holder;

use crate::camera;
use crate::channels::{ANIMATION, time_of, visibility_channel};
use crate::company::Company;
use crate::empty;
use crate::error::{Error, Result};
use crate::figure::{Baked, posed};
use crate::light::Lit;
use crate::performance::{Actor, Performance};
use crate::prop::{Placements, wrapped};
use crate::source::{FigureSource, SceneSource};
use crate::{MotionFormat, Options};

const LIGHTS: &str = "Lights";
const LIQUIDS: &str = "Liquids";

struct Placed<'a> {
    figure: &'a FigureSource,
    nodes: Vec<NodeId>,
}

pub(crate) fn scene(source: &SceneSource, format: MotionFormat, options: Options) -> Result<Baked> {
    let frames = source.last_frame as usize + 1;
    let company = Company::focusing(
        &source.figures,
        frames,
        |_| true,
        source.look.focus.as_deref(),
    );
    let mut model = Model::default();
    model.animations.push(Animation::new(source.name.clone()));
    let mut warnings = Vec::new();

    let mut placed = Vec::new();
    for (figure, performance) in company.members() {
        let Baked {
            model: part,
            warnings: noted,
        } = posed(&figure.name, &figure.model, performance, options.meshes);
        warnings.extend(noted);
        let holder = group(&mut model, &figure.name, None);
        switch(&mut model, holder, &performance.visible);
        let nodes = model.adopt(part, Some(holder), ANIMATION);
        placed.push(Placed { figure, nodes });
    }

    if let Some(motion) = source.camera.as_ref().filter(|motion| !motion.is_empty()) {
        let baked = camera::animated(motion, &company, frames)?;
        warnings.extend(baked.warnings);
        model.adopt(baked.model, None, ANIMATION);
    }

    for prop in &source.props {
        let performance = Performance::of(&Actor::prop(prop), frames);
        let placements = Placements::of(prop, &source.props, &company, &performance, frames);
        let bone = placements.held_anchor().and_then(|holder| {
            let Holder::Figure(anchor) = holder else {
                return None;
            };
            let held = placed
                .iter()
                .find(|held| held.figure.name == anchor.figure)?;
            Some(held.nodes[held.figure.bone(&anchor.bone)?.index()])
        });
        let baked = match bone {
            Some(_) => wrapped(
                prop,
                &performance,
                &placements.locals,
                &placements.visible,
                options.meshes,
            ),
            None => wrapped(
                prop,
                &performance,
                &placements.world_transforms(),
                &placements.visible,
                options.meshes,
            ),
        };
        warnings.extend(baked.warnings);
        model.adopt(baked.model, bone, ANIMATION);
    }

    let lit = Lit::of(&source.look, &company, frames)?;
    if !lit.is_dark() {
        let baked = lit.model(format);
        warnings.extend(baked.warnings);
        let holder = group(&mut model, LIGHTS, None);
        model.adopt(baked.model, Some(holder), ANIMATION);
    }

    if !source.emitters.is_empty() {
        let holder = group(&mut model, LIQUIDS, None);
        for emitter in &source.emitters {
            let baked = empty::emitter(emitter, &company, frames);
            warnings.extend(baked.warnings);
            model.adopt(baked.model, Some(holder), ANIMATION);
        }
    }

    if !source.wind.is_empty() {
        let baked = empty::wind(&source.wind, frames);
        model.adopt(baked.model, None, ANIMATION);
    }

    if model.roots.is_empty() {
        return Err(Error::NoMotion);
    }
    span(&mut model, time_of(source.last_frame));
    Ok(Baked { model, warnings })
}

fn group(model: &mut Model, name: &str, parent: Option<NodeId>) -> NodeId {
    let id = NodeId(model.nodes.len() as u32);
    model.nodes.push(Node {
        parent,
        ..Node::new(name)
    });
    match parent {
        Some(parent) => model.nodes[parent.index()].children.push(id),
        None => model.roots.push(id),
    }
    id
}

fn switch(model: &mut Model, node: NodeId, visible: &[bool]) {
    match visibility_channel(node, visible) {
        Some(channel) => model.property_channels.push(channel),
        None => model.nodes[node.index()].hidden = visible.first() == Some(&false),
    }
}

fn span(model: &mut Model, end: f32) {
    if model.animation_duration(ANIMATION) >= end || end <= 0.0 {
        return;
    }
    let root = model.roots[0];
    let rest = model.node(root).transform.translation;
    model.animations[ANIMATION.index()].channels.push(Channel {
        target: root,
        track: Track::Translation(Curve::linear(vec![0.0, end], vec![rest, rest])),
    });
}
