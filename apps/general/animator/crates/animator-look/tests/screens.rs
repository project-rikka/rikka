use std::sync::Arc;

use animator_look::screen::{CAMERA, SLOT, SOURCE, SPEED, VIDEO};
use animator_look::{
    GraphRef, Look, LookFile, LookKey, LookValue, Name, Plans, SCREEN_MATERIAL, Slot, SlotEdit,
    SocketKey, Target, mirror_material, screen_material, screen_nodes,
};
use animator_screen::{Display, Fit, Footage, Source, SourceKind, Timing};
use rikka_mmd::VmdCurve;
use rikka_shader_graph::Graph;

use crate::support::library;

const CLIP: &str = "/home/me/scene/clips/dance.mp4";

fn video() -> Display {
    Display {
        source: Source::Video(Footage {
            path: CLIP.into(),
            timing: Timing {
                start: 2.0,
                speed: 1.5,
                looping: true,
                trim_in: 0.5,
                trim_out: 0.0,
            },
        }),
        fit: Fit::Fit,
    }
}

fn showing(graph: Graph) -> Look {
    let mut look = Look::default();
    look.materials
        .insert(SCREEN_MATERIAL.to_owned(), Arc::new(graph));
    look.slots
        .assign(Name::new("TV"), 0, Some(SCREEN_MATERIAL.into()));
    look
}

fn read_back(look: &Look, frame: f32) -> Vec<Display> {
    let mut plans = Plans::default();
    let evaluated = plans
        .evaluate(look, library(), frame, frame / 30.0)
        .expect("the look plans");
    evaluated
        .screens(SCREEN_MATERIAL)
        .into_iter()
        .map(|screen| screen.display)
        .collect()
}

#[test]
fn screen_materials_read_back_their_source() {
    let cases = [
        video(),
        Display {
            source: Source::Camera("Phone camera".into()),
            fit: Fit::Fill,
        },
        Display {
            source: Source::Image("/home/me/scene/poster.png".into()),
            fit: Fit::Stretch,
        },
        Display::default(),
    ];
    for display in cases {
        let graph = screen_material(library(), &display).expect("a screen material");
        assert_eq!(
            read_back(&showing(graph), 0.0),
            std::slice::from_ref(&display),
            "{display:?}"
        );
    }
    let mirror = mirror_material(library()).expect("a mirror material");
    assert_eq!(
        read_back(&showing(mirror), 0.0),
        [Display {
            source: Source::Mirror,
            fit: Fit::Stretch,
        }]
    );
}

#[test]
fn keyed_screen_inputs_drive_the_source() {
    let mut look = showing(screen_material(library(), &video()).expect("a screen material"));
    let node = screen_nodes(&look.materials[SCREEN_MATERIAL])
        .pop()
        .expect("a screen node");
    let target = |port: &str| {
        Target::Socket(SocketKey::new(
            GraphRef::Material(SCREEN_MATERIAL.into()),
            node.socket(port),
        ))
    };
    for (frame, speed) in [(0, 1.0), (30, 3.0)] {
        look.keys.apply(look.keys.inserting(LookKey {
            target: target(SPEED),
            frame,
            value: LookValue::Float(speed),
            curve: VmdCurve::LINEAR,
        }));
    }
    for (frame, source) in [(0, SourceKind::Video), (40, SourceKind::Mirror)] {
        look.keys.apply(look.keys.inserting(LookKey {
            target: target(SOURCE),
            frame,
            value: LookValue::Choice(source.option() as u32),
            curve: VmdCurve::LINEAR,
        }));
    }
    let speed_at = |frame: f32| match &read_back(&look, frame)[0].source {
        Source::Video(footage) => footage.timing.speed,
        other => panic!("frame {frame} shows {other:?}"),
    };
    assert!((speed_at(15.0) - 2.0).abs() < 1e-3);
    assert_eq!(read_back(&look, 45.0)[0].source, Source::Mirror);
}

#[test]
fn screen_files_keep_media_relative_and_names_as_they_are() {
    let library = library();
    let camera = Display {
        source: Source::Camera("Camera 2".into()),
        fit: Fit::Fill,
    };
    let mut look = showing(screen_material(library, &video()).expect("a screen material"));
    look.materials.insert(
        "Monitor".into(),
        Arc::new(screen_material(library, &camera).expect("a camera screen")),
    );
    let mut saved = look.clone();
    saved
        .map_assets(library, |path| {
            path.strip_prefix("/home/me/scene/")
                .unwrap_or(path)
                .to_owned()
        })
        .expect("maps");
    let text = serde_json::to_string(&LookFile::from_look(&saved)).expect("serializes");
    assert!(text.contains("\"clips/dance.mp4\""), "{text}");
    assert!(text.contains("\"Camera 2\""), "{text}");
    let file: LookFile = serde_json::from_str(&text).expect("deserializes");
    let mut loaded = file.look(library).expect("validates");
    assert_eq!(loaded, saved);
    loaded
        .map_assets(library, |path| format!("/home/me/scene/{path}"))
        .expect("maps back");
    assert_eq!(loaded, look);

    assert!(text.contains("\"camera\":\"Camera 2\""), "{text}");
    let wrong = text.replace("\"camera\":\"Camera 2\"", "\"cameraman\":\"Camera 2\"");
    let refused: Result<LookFile, _> = serde_json::from_str(&wrong);
    assert!(
        refused.map_or(true, |file| file.look(library).is_err()),
        "a socket the screen node lacks is refused"
    );
}

#[test]
fn only_the_shown_inputs_reach_the_shader() {
    let graph = screen_material(library(), &video()).expect("a screen material");
    let material = graph
        .material(library(), "screen")
        .expect("the screen material generates");
    let ports: Vec<&str> = material
        .sockets
        .iter()
        .map(|socket| socket.at.port.as_str())
        .collect();
    assert!(
        ports.contains(&SLOT),
        "the slot is always a live input: {ports:?}"
    );
    for host in [SOURCE, CAMERA, VIDEO, SPEED] {
        assert!(
            !ports.contains(&host),
            "{host} stays with the host: {ports:?}"
        );
    }
    assert!(material.source.contains("rikka_screen_soft"));
}

#[test]
fn screen_slots_remember_the_material_they_cover() {
    let library = library();
    let mut look = showing(screen_material(library, &video()).expect("a screen material"));
    look.materials.insert(
        "Glass".into(),
        Arc::new(mirror_material(library).expect("a material")),
    );
    look.slots.apply(SlotEdit::Replace {
        figure: Name::new("TV"),
        material: 0,
        slot: Some(Slot {
            material: Some(SCREEN_MATERIAL.into()),
            under: Some("Glass".into()),
            values: Default::default(),
        }),
    });
    let text = serde_json::to_string(&LookFile::from_look(&look)).expect("serializes");
    assert!(text.contains("\"under\":\"Glass\""), "{text}");
    let file: LookFile = serde_json::from_str(&text).expect("deserializes");
    assert_eq!(file.look(library).expect("validates"), look);
    let covered = |look: &Look| {
        look.slots
            .slot(Name::new("TV"), 0)
            .and_then(|slot| slot.under.clone())
    };
    let undo = look.slots.rename_material("Glass", "Frosted");
    assert_eq!(covered(&look).as_deref(), Some("Frosted"));
    look.slots.apply(undo);
    assert_eq!(covered(&look).as_deref(), Some("Glass"));
}
