use animator_fluid::{EmitterSetting, EmitterState, Shape};
use animator_wind::{WindMotion, WindSetting};
use rikka_model::glam::{Quat, Vec3};
use rikka_model::{
    Animation, Model, Node, NodeId, Property, PropertyChannel, PropertyTrack, Transform, Warning,
};

use crate::channels::{ANIMATION, changes, number_properties, switches, transform_channels};
use crate::company::{Company, last_anchored_frame};
use crate::figure::Baked;
use crate::light::facing;
use crate::source::{EmitterSource, FigureSource};

pub(crate) const SUBJECT: &str = "rikka_subject";
pub(crate) const WIND: &str = "Wind";
const POURING: &str = "pouring";
const TARGET: &str = "Target";

pub(crate) fn emitter_frames(source: &EmitterSource, figures: &[FigureSource]) -> usize {
    let figure_end = last_anchored_frame(figures, &anchor_figures(source));
    source.emitter.last_frame().max(figure_end) as usize + 1
}

pub(crate) fn anchor_figures(source: &EmitterSource) -> Vec<String> {
    [&source.emitter.launch.anchor, &source.emitter.target.anchor]
        .into_iter()
        .filter_map(|anchor| match anchor {
            animator_fluid::Anchor::Bone { figure, .. } => Some(figure.clone()),
            animator_fluid::Anchor::World => None,
        })
        .collect()
}

pub(crate) fn emitter(source: &EmitterSource, company: &Company<'_>, frames: usize) -> Baked {
    let emitter = &source.emitter;
    let mut warnings = Vec::new();
    let mut lost = false;
    let states: Vec<EmitterState> = (0..frames)
        .map(|frame| emitter.sample(frame as f32))
        .collect();
    let locate = |frame: usize| move |figure: &str, bone: &str| company.locate(figure, bone, frame);
    let mut launches = Vec::with_capacity(frames);
    let mut targets = Vec::with_capacity(frames);
    for (frame, state) in states.iter().enumerate() {
        let launch = state.launch.world(locate(frame));
        let target = state.target.world(locate(frame));
        lost |= launch.is_none() || target.is_none();
        launches.push(launch.unwrap_or(state.launch.offset));
        targets.push(target.unwrap_or(state.target.offset));
    }
    if lost {
        warnings.push(Warning::Unsupported(format!(
            "a bone {} is attached to is missing, so it is placed in world space",
            emitter.name
        )));
    }
    let placements: Vec<Transform> = states
        .iter()
        .zip(launches.iter().zip(&targets))
        .map(|(state, (launch, target))| {
            let heading = match &state.shape {
                Shape::Surface { .. } => None,
                Shape::Drip => Some(source.gravity),
                _ => Some(state.throw(*launch, *target, source.gravity).velocity),
            };
            Transform {
                translation: match state.shape.launches() {
                    true => *launch,
                    false => Vec3::ZERO,
                },
                rotation: heading
                    .filter(|heading| heading.length_squared() > 0.0)
                    .map_or(Quat::IDENTITY, facing),
                scale: Vec3::ONE,
            }
        })
        .collect();

    let mut model = Model::default();
    model.animations.push(Animation::new(emitter.name.clone()));
    let mut node = Node::new(emitter.name.clone())
        .transform(placements[0])
        .property(Property::new(SUBJECT, "liquid emitter"))
        .property(Property::new("shape", emitter.shape.id()))
        .property(Property::new("aim", emitter.aim.id()))
        .property(Property::new("liquid", liquid_name(source)))
        .property(Property::new("pour_start", emitter.pour.start() as f32))
        .property(Property::new("pour_seconds", emitter.pour.seconds()));
    match &emitter.shape {
        Shape::Blob { size } => node = node.property(Property::new("blob_size", *size)),
        Shape::Surface { figure, .. } => {
            node = node.property(Property::new("surface_figure", figure.as_str()));
        }
        _ => {}
    }
    let root = place(&mut model, node, &placements);
    let settings = emitter
        .rows()
        .filter(|setting| !matches!(setting, EmitterSetting::Launch | EmitterSetting::Target))
        .map(|setting| {
            let samples: Vec<f32> = states
                .iter()
                .map(|state| state.levels.get(setting).unwrap_or_default())
                .collect();
            (setting.id(), samples)
        });
    number_properties(&mut model, root, settings);
    let pouring: Vec<bool> = states.iter().map(|state| state.on).collect();
    model.nodes[root.index()]
        .properties
        .push(Property::new(POURING, pouring[0]));
    if changes(&pouring) {
        model.property_channels.push(PropertyChannel {
            animation: ANIMATION,
            target: root,
            track: PropertyTrack::Flag {
                name: POURING.to_owned(),
                switches: switches(&pouring),
            },
        });
    }
    if emitter.shape.aims() {
        let aims: Vec<Transform> = targets
            .iter()
            .map(|target| Transform {
                translation: *target,
                ..Transform::IDENTITY
            })
            .collect();
        let target = Node::new(format!("{} {TARGET}", emitter.name))
            .transform(aims[0])
            .property(Property::new(SUBJECT, "liquid emitter target"));
        place(&mut model, target, &aims);
    }
    Baked { model, warnings }
}

pub(crate) fn wind(motion: &WindMotion, frames: usize) -> Baked {
    let levels: Vec<_> = (0..frames)
        .map(|frame| motion.levels_at(frame as f32))
        .collect();
    let placements: Vec<Transform> = levels
        .iter()
        .map(|levels| Transform {
            rotation: Quat::from_rotation_y(levels.yaw.to_radians())
                * Quat::from_rotation_x(levels.pitch.to_radians()),
            ..Transform::IDENTITY
        })
        .collect();
    let mut model = Model::default();
    model.animations.push(Animation::new(WIND));
    let node = Node::new(WIND)
        .transform(placements[0])
        .property(Property::new(SUBJECT, "wind"));
    let root = place(&mut model, node, &placements);
    let settings = WindSetting::ALL.iter().map(|setting| {
        let samples: Vec<f32> = levels.iter().map(|levels| levels.get(*setting)).collect();
        (setting.id(), samples)
    });
    number_properties(&mut model, root, settings);
    Baked {
        model,
        warnings: Vec::new(),
    }
}

pub(crate) fn wind_frames(motion: &WindMotion) -> usize {
    motion.last_frame() as usize + 1
}

fn place(model: &mut Model, node: Node, placements: &[Transform]) -> NodeId {
    let id = NodeId(model.nodes.len() as u32);
    let rest = node.transform;
    model.nodes.push(node);
    model.roots.push(id);
    model.animations[ANIMATION.index()]
        .channels
        .extend(transform_channels(id, placements, rest));
    id
}

fn liquid_name(source: &EmitterSource) -> String {
    let formula = &source.emitter.liquid;
    match formula.overrides().next() {
        Some(_) => format!("custom {}", formula.preset().id()),
        None => formula.preset().id().to_owned(),
    }
}
