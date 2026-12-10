use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use animator_cloth::{FigurePhysics, PhysicsMode};
use animator_document::{
    Collect, Error, FigureRecord, FileKind, OutputSize, PlacedProp, PropRecord, Reference, Scene,
    SceneSettings,
};
use animator_fluid::{Emitter, EmitterId, FluidSettings, Gravity, Shape, Wetness};
use animator_motion::{MorphKey, Take};
use animator_prop::{Anchor, PropSetting};
use animator_sound::{Placement, Rendering, SoundClip, Source};
use animator_wind::WindSetting;
use rikka_mmd::{VmdCameraFrame, VmdCameraInterpolation, VmdCurve};
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::ClothSettings;

fn settings() -> SceneSettings {
    SceneSettings {
        output: OutputSize {
            width: 1080,
            height: 1920,
        },
        physics: false,
        liquid: FluidSettings {
            wetness: Wetness::Off,
            gravity: Gravity::Custom(Vec3::new(0.0, -3.0, 0.0)),
            ..FluidSettings::default()
        },
    }
}

fn scene(folder: &Path) -> Scene {
    let mut scene = Scene::new(settings());
    scene.figures.push(FigureRecord {
        name: "Miku".to_owned(),
        model: folder.join("models/miku/miku.pmx"),
        member: Some("Assets/Miku/Miku.fbx".to_owned()),
        take: Take {
            morphs: [MorphKey {
                morph: "あ".into(),
                frame: 9,
                weight: 0.3,
                curve: VmdCurve::LINEAR,
            }]
            .into_iter()
            .collect(),
            ..Take::default()
        },
        cloth: ClothSettings::new(),
        physics: FigurePhysics {
            mode: PhysicsMode::Bones,
            gravity: 0.4,
        },
    });
    scene.camera = Some(
        [VmdCameraFrame {
            frame: 30,
            distance: -4.5,
            target: Vec3::new(0.0, 1.2, 0.0),
            rotation: Vec3::ZERO,
            interpolation: VmdCameraInterpolation::default(),
            angle: 30,
            perspective: true,
        }]
        .into_iter()
        .collect(),
    );
    scene
        .emitters
        .push(Emitter::new(EmitterId(0), "hose", Shape::Shower));
    scene.wind.levels.set(WindSetting::Speed, 4.0);
    let mut stage = PropRecord::default();
    stage.motion.levels.set(PropSetting::Z, -2.0);
    scene.stage = Some(PlacedProp {
        name: "Hall".to_owned(),
        model: folder.join("props/hall.pmx"),
        member: None,
        record: stage,
    });
    scene.accessories.push(PlacedProp {
        name: "Fan".to_owned(),
        model: Path::new("/elsewhere/fan.pmx").to_path_buf(),
        member: None,
        record: PropRecord::default(),
    });
    scene.sound.set_rendering(Rendering::Headphones);
    let track = scene.sound.add_track("Voice");
    scene
        .sound
        .place_clip(
            track,
            SoundClip::new(folder.join("sounds/line.flac"), 12.0).with_start(2.0),
        )
        .expect("the clip fits");
    scene
        .sound
        .set_placement(
            track,
            Placement::default().to_spatial(Source::Bone(Anchor {
                figure: "Miku".to_owned(),
                bone: "頭".to_owned(),
            })),
        )
        .expect("places");
    scene
}

fn touch(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("creates folders");
    fs::write(path, text).expect("writes");
}

fn scene_path(folder: &Path) -> PathBuf {
    folder.join(format!("dance.{}", Scene::EXTENSION))
}

#[test]
fn scene_round_trips_with_relative_paths() {
    let folder = tempfile::tempdir().expect("a folder");
    let scene = scene(folder.path());
    let path = scene_path(folder.path());
    scene.save(&path).expect("saves");
    let text = fs::read_to_string(&path).expect("reads");
    assert!(text.contains("\"format\": \"rikka-animate\""), "{text}");
    assert!(
        text.contains("\"relative\": \"models/miku/miku.pmx\""),
        "{text}"
    );
    assert_eq!(Scene::load(&path).expect("loads"), scene);
    let kinds: Vec<FileKind> = scene
        .references()
        .expect("lists")
        .into_iter()
        .map(|reference| reference.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            FileKind::Prop,
            FileKind::Model,
            FileKind::Prop,
            FileKind::Sound
        ]
    );
}

#[test]
fn moved_scene_finds_files_beside_it() {
    let parent = tempfile::tempdir().expect("a folder");
    let first = parent.path().join("first");
    let scene = scene(&first);
    for reference in scene.references().expect("lists") {
        if reference.path.starts_with(&first) {
            touch(&reference.path, "data");
        }
    }
    scene.save(scene_path(&first)).expect("saves");
    let moved = parent.path().join("moved");
    fs::rename(&first, &moved).expect("moves the folder");
    let loaded = Scene::load(scene_path(&moved)).expect("loads");
    let moved = fs::canonicalize(&moved).expect("exists");
    assert_eq!(loaded.figures[0].model, moved.join("models/miku/miku.pmx"));
    assert_eq!(
        loaded.stage.as_ref().map(|stage| stage.model.clone()),
        Some(moved.join("props/hall.pmx"))
    );
    let media: Vec<&Path> = loaded.sound.media().into_iter().collect();
    assert_eq!(media, [moved.join("sounds/line.flac")]);
    assert_eq!(
        loaded.accessories[0].model,
        Path::new("/elsewhere/fan.pmx"),
        "a missing file keeps its recorded path"
    );
}

#[test]
fn relinking_replaces_mapped_files() {
    let mut scene = scene(Path::new("/old"));
    let links = BTreeMap::from([(
        PathBuf::from("/old/sounds/line.flac"),
        PathBuf::from("/new/line.wav"),
    )]);
    scene.relink(&links).expect("relinks");
    let references = scene.references().expect("lists");
    assert!(references.contains(&Reference {
        path: PathBuf::from("/new/line.wav"),
        kind: FileKind::Sound,
    }));
    assert!(
        !references
            .iter()
            .any(|reference| reference.path == Path::new("/old/sounds/line.flac"))
    );
}

#[test]
fn collecting_names_files_without_collisions() {
    let root = tempfile::tempdir().expect("a folder");
    let origin = root.path().join("project");
    let mut scene = scene(&origin);
    let away = root.path().join("away");
    for (folder, name) in [("one", "song"), ("two", "song")] {
        let track = scene.sound.add_track(folder);
        scene
            .sound
            .place_clip(
                track,
                SoundClip::new(away.join(folder).join(format!("{name}.flac")), 4.0),
            )
            .expect("the clip fits");
    }
    scene.accessories[0].model = away.join("fan/fan.pmx");
    for reference in scene.references().expect("lists") {
        touch(&reference.path, &reference.path.to_string_lossy());
    }
    touch(&away.join("fan/textures/fan.png"), "fan texture");
    let into = root.path().join("collected");
    touch(&into.join("sounds/song.flac"), "already here");
    touch(&scene_path(&into), "another scene");
    let collection = scene
        .collected(&collect(&into, &origin).with_companions(
            away.join("fan/fan.pmx"),
            [PathBuf::from("textures/fan.png")],
        ))
        .expect("plans");
    collection.write().expect("writes");
    assert_eq!(
        collection.path(),
        into.join(format!("dance 2.{}", Scene::EXTENSION))
    );
    assert_eq!(
        fs::read_to_string(scene_path(&into)).expect("kept"),
        "another scene"
    );
    assert_eq!(
        Scene::load(collection.path()).expect("loads"),
        collection.scene
    );
    let placed: BTreeMap<PathBuf, PathBuf> = collection
        .copies
        .iter()
        .map(|copy| {
            (
                copy.from.clone(),
                copy.to.strip_prefix(&into).expect("inside").to_path_buf(),
            )
        })
        .collect();
    let expected = [
        (origin.join("models/miku/miku.pmx"), "models/miku/miku.pmx"),
        (origin.join("props/hall.pmx"), "props/hall.pmx"),
        (origin.join("sounds/line.flac"), "sounds/line.flac"),
        (away.join("one/song.flac"), "sounds/song 2.flac"),
        (away.join("two/song.flac"), "sounds/song 3.flac"),
        (away.join("fan/fan.pmx"), "props/fan/fan.pmx"),
        (
            away.join("fan/textures/fan.png"),
            "props/fan/textures/fan.png",
        ),
    ];
    for (from, to) in expected {
        assert_eq!(
            placed.get(&from),
            Some(&PathBuf::from(to)),
            "{}",
            from.display()
        );
        let copied = fs::read_to_string(into.join(to)).expect("copied");
        let original = fs::read_to_string(&from).expect("original");
        assert_eq!(copied, original);
    }
    assert_eq!(
        fs::read_to_string(into.join("sounds/song.flac")).expect("kept"),
        "already here"
    );
    for reference in collection.scene.references().expect("lists") {
        assert!(
            reference.path.starts_with(&into),
            "{}",
            reference.path.display()
        );
    }
}

fn local_scene(folder: &Path) -> Scene {
    let mut scene = scene(folder);
    scene.accessories[0].model = folder.join("props/fan.pmx");
    for reference in scene.references().expect("lists") {
        touch(&reference.path, "original");
    }
    scene
}

fn collect(into: &Path, origin: &Path) -> Collect {
    Collect::new(into, format!("dance.{}", Scene::EXTENSION)).with_document(scene_path(origin))
}

#[test]
fn collecting_never_writes_over_files_that_appear_after_planning() {
    let root = tempfile::tempdir().expect("a folder");
    let origin = root.path().join("project");
    let mut scene = local_scene(&origin);
    let song = root.path().join("away/song.flac");
    touch(&song, "original");
    let track = scene.sound.add_track("away");
    scene
        .sound
        .place_clip(track, SoundClip::new(song, 4.0))
        .expect("the clip fits");
    let into = root.path().join("collected");
    let cases = [
        ("a copied file", into.join("sounds/song.flac")),
        ("the scene file", scene_path(&into)),
    ];
    for (case, appeared) in cases {
        let _ = fs::remove_dir_all(&into);
        let collection = scene.collected(&collect(&into, &origin)).expect("plans");
        touch(&appeared, "appeared");
        let written = collection.write();
        assert!(
            matches!(&written, Err(Error::Taken(path)) if *path == appeared),
            "{case}: {written:?}"
        );
        assert_eq!(
            fs::read_to_string(&appeared).expect("kept"),
            "appeared",
            "{case}"
        );
    }
}

#[test]
fn collecting_into_the_scene_folder_rewrites_the_scene() {
    let folder = tempfile::tempdir().expect("a folder");
    let scene = local_scene(folder.path());
    let document = scene_path(folder.path());
    scene.save(&document).expect("saves");
    let collection = scene
        .collected(&collect(folder.path(), folder.path()))
        .expect("plans");
    collection.write().expect("writes");
    assert_eq!(collection.path(), document);
    assert_eq!(Scene::load(&document).expect("loads"), scene);
}

#[test]
fn rejects_invalid_scene_settings() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = scene_path(folder.path());
    scene(folder.path()).save(&path).expect("saves");
    let text = fs::read_to_string(&path).expect("reads");
    let cases = [
        ("\"width\": 1080", "\"width\": 0"),
        ("\"capacity\": 500000", "\"capacity\": 1"),
    ];
    for (from, to) in cases {
        assert!(text.contains(from), "{from} in {text}");
        fs::write(&path, text.replacen(from, to, 1)).expect("writes");
        let refused = Scene::load(&path);
        assert!(
            matches!(
                refused,
                Err(Error::InvalidOutput { .. } | Error::InvalidLiquid("capacity"))
            ),
            "{to}: {refused:?}"
        );
    }
}
