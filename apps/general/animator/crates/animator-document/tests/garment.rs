use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_document::{
    FileKind, OutputSize, PlacedProp, PropRecord, Reference, Scene, SceneSettings,
};
use animator_fluid::FluidSettings;
use animator_garment::{Drape, Garment, Grip, Origin, Shape};
use animator_prop::{Board, BuiltinModel, Holder, PropSource};
use rikka_model_core::ModelFile;
use rikka_model_core::glam::{Vec3, Vec4};

fn garment(model: &Path) -> Garment {
    Garment {
        model: ModelFile::new(model),
        materials: vec!["スカート".into()],
        drape: Drape::Hang(Grip {
            width: 1.5,
            depth: 0.03,
        }),
        origin: Origin::Copied,
        hang: Some(Vec3::new(0.0, 0.85, 0.0)),
        shape: Some(Arc::new(Shape {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::new(0.0, -0.5, 0.25)],
            normals: vec![Vec3::Z; 3],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); 3],
        })),
    }
}

fn wardrobe_scene(folder: &Path) -> Scene {
    let mut scene = Scene::new(SceneSettings {
        output: OutputSize {
            width: 1920,
            height: 1080,
        },
        physics: true,
        liquid: FluidSettings::default(),
    });
    scene.accessories.push(PlacedProp {
        name: "Rail".to_owned(),
        source: PropSource::Builtin(BuiltinModel::Board(Board::default())),
        record: PropRecord::default(),
    });
    let mut hung = PropRecord::default();
    hung.motion.anchor = Some(Holder::item("Rail", None));
    scene.accessories.push(PlacedProp {
        name: "Miku Bottom".to_owned(),
        source: PropSource::Garment(garment(&folder.join("models/miku.pmx"))),
        record: hung,
    });
    scene
}

#[test]
fn taken_off_garments_round_trip_with_their_settled_shape() {
    let folder = tempfile::tempdir().expect("a folder");
    let scene = wardrobe_scene(folder.path());
    let path = folder.path().join(format!("closet.{}", Scene::EXTENSION));
    scene.save(&path).expect("saves");
    let text = std::fs::read_to_string(&path).expect("reads");
    assert!(text.contains("\"origin\": \"copied\""), "{text}");
    assert!(text.contains("\"mode\": \"hang\""), "{text}");
    assert!(text.contains("\"relative\": \"models/miku.pmx\""), "{text}");
    assert_eq!(Scene::load(&path).expect("loads"), scene);
    assert_eq!(
        scene.references().expect("lists"),
        [Reference {
            path: folder.path().join("models/miku.pmx"),
            kind: FileKind::Prop,
        }]
    );
}

#[test]
fn relinking_moves_a_garment_to_its_model_new_place() {
    let mut scene = wardrobe_scene(Path::new("/old"));
    scene
        .relink(&BTreeMap::from([(
            PathBuf::from("/old/models/miku.pmx"),
            PathBuf::from("/new/miku.pmx"),
        )]))
        .expect("relinks");
    let moved = scene.accessories[1]
        .source
        .garment()
        .map(|garment| garment.model.path().to_path_buf());
    assert_eq!(moved, Some(PathBuf::from("/new/miku.pmx")));
}

#[test]
fn garments_without_materials_are_refused() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join(format!("closet.{}", Scene::EXTENSION));
    wardrobe_scene(folder.path()).save(&path).expect("saves");
    let text = std::fs::read_to_string(&path).expect("reads");
    let bare = text.replacen("\"スカート\"", "\"  \"", 1);
    std::fs::write(&path, bare).expect("writes");
    assert!(Scene::load(&path).is_err());
}
