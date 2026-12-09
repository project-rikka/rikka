use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use animator_body::Faces;
use animator_cast::{Eye, Figure, TakePlayback, gaze};
use animator_motion::{Take, Target};
use animator_motion_export::{FigureSource, MotionFormat, Options, Piece, PropSource, export};
use animator_prop::{PropKind, PropMotion};
use rikka_model::glam::{Mat4, Vec3};
use rikka_model::mmd::{FRAMES_PER_SECOND, Vmd};
use rikka_model::{
    AnimationId, Import, ImportOptions, Instance, Model, ModelBuilder, Node, Transform, registry,
};
use rikka_physics_tailor::ClothSettings;

const MIKU: &[u8] = include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/miku.pmx");
const DANCE: &[u8] =
    include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/motion.vmd");
pub(crate) const LAST_FRAME: u32 = 45;
pub(crate) const COMPARED_FRAMES: [u32; 4] = [0, 11, 26, LAST_FRAME];
pub(crate) const NEAR: f32 = 2e-3;
pub(crate) const UPPER_BODY: [&str; 4] = ["頭", "首", "左ひじ", "右手首"];
pub(crate) const WRIST: &str = "右手首";

fn dance() -> Vmd {
    let mut motion = Vmd::read(DANCE, &ImportOptions::default()).expect("the sample motion reads");
    motion.bones.retain(|key| key.frame <= LAST_FRAME);
    motion.morphs.retain(|key| key.frame <= LAST_FRAME);
    motion.properties.retain(|key| key.frame <= LAST_FRAME);
    motion.cameras.clear();
    motion
}

pub(crate) fn miku() -> Model {
    Import::named_bytes("miku.pmx", MIKU.to_vec(), registry())
        .run()
        .expect("the sample figure reads")
}

pub(crate) fn figure(human: bool) -> Figure {
    let mut figure = Figure::load("miku".into(), miku(), None, ClothSettings::new(), None).figure;
    if !human {
        figure.body = None;
    }
    let take = Arc::new(Take::from_vmd(
        Target {
            model: &figure.model,
            body: figure.body.as_deref(),
            faces: &figure.faces,
        },
        dance(),
    ));
    figure.playback = Some(Arc::new(TakePlayback::bind(
        &figure.model,
        &take,
        figure.performer(),
        &Eye::default(),
    )));
    figure.take = take;
    figure
}

pub(crate) fn piece(figure: &Figure) -> Piece {
    Piece::Figure {
        figure: Box::new(FigureSource::of(figure)),
        figures: Vec::new(),
    }
}

pub(crate) fn hat_model() -> Model {
    let mut builder = ModelBuilder::new();
    let crown = builder.add_node(Node::new("crown"));
    let brim =
        builder.add_node(Node::new("brim").transform(Transform::from_translation(Vec3::Y * 0.1)));
    builder.attach(crown, brim);
    builder.finish().expect("a valid prop model")
}

pub(crate) fn prop(name: &str, kind: PropKind, model: Model, motion: PropMotion) -> PropSource {
    PropSource {
        name: name.to_owned(),
        kind,
        faces: Arc::new(Faces::from_model(&model)),
        model: Arc::new(model),
        motion,
        take: Arc::default(),
        playback: None,
    }
}

pub(crate) fn written(piece: &Piece, format: MotionFormat, folder: &Path, name: &str) -> Model {
    let written =
        export(piece, format, Options::default(), &folder.join(name)).expect("the piece exports");
    Import::open(&written.path, registry())
        .run()
        .expect("the written file reads")
}

pub(crate) fn named_positions(instance: &Instance) -> HashMap<String, Vec3> {
    let model = instance.model();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for node in &model.nodes {
        *seen.entry(node.name.clone()).or_default() += 1;
    }
    model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| seen[&node.name] == 1)
        .map(|(index, node)| {
            let (_, _, translation) = instance.worlds()[index].to_scale_rotation_translation();
            (node.name.clone(), translation)
        })
        .collect()
}

fn performing(figure: &Figure, frame: u32) -> Instance {
    let mut instance = Instance::new(Arc::clone(&figure.model));
    let playback = figure.playback.as_deref().unwrap();
    let posed = playback.perform(
        figure.body.as_deref(),
        &Default::default(),
        &mut instance,
        frame as f32 / FRAMES_PER_SECOND,
    );
    if let (Some(body), Some(human)) = (&figure.body, &posed.human) {
        gaze(&mut instance, body, human);
    }
    instance.refresh();
    instance
}

pub(crate) fn performed(figure: &Figure, frame: u32) -> HashMap<String, Vec3> {
    named_positions(&performing(figure, frame))
}

pub(crate) fn bone_world(figure: &Figure, bone: &str, frame: u32) -> Mat4 {
    let instance = performing(figure, frame);
    let node = figure.model.find_node(bone).expect("the bone exists");
    instance.worlds()[node.index()]
}

pub(crate) fn playing(model: Model, frame: u32) -> Instance {
    let mut instance = Instance::new(Arc::new(model));
    instance.play(AnimationId(0));
    instance.seek(frame as f32 / FRAMES_PER_SECOND);
    instance
}

pub(crate) fn played(model: Model, frame: u32) -> HashMap<String, Vec3> {
    named_positions(&playing(model, frame))
}

pub(crate) fn world_of(instance: &Instance, name: &str) -> Mat4 {
    let node = instance.model().find_node(name).expect("the node exists");
    instance.worlds()[node.index()]
}

pub(crate) fn assert_follows(
    expected: &HashMap<String, Vec3>,
    actual: &HashMap<String, Vec3>,
    names: &[&str],
) {
    for name in names {
        let (Some(want), Some(got)) = (expected.get(*name), actual.get(*name)) else {
            panic!("{name} is in both models");
        };
        assert!(
            want.distance(*got) < NEAR,
            "{name}: {got} strays from {want}"
        );
    }
}

pub(crate) fn assert_near(want: Vec3, got: Vec3, what: &str) {
    assert!(
        want.distance(got) < NEAR,
        "{what}: {got} strays from {want}"
    );
}
