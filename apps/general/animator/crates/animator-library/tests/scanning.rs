use std::path::Path;
use std::time::{Duration, SystemTime};

use animator_library::{Details, Fit, Locations, Shelf};
use rikka_model::rk3d::FromFile;
use rikka_model::{ModelFile, registry};
use rikka_rk3d::{Key, Outfit, OutfitDefinition, Overwrite};

use crate::support::{AVATAR, DANCE, MIKU, Opened, WALK, names, put, stl, unity_package, vmd, wav};

#[test]
fn unchanged_files_keep_their_details_across_starts() {
    let root = tempfile::tempdir().expect("temporary folder");
    put(root.path(), "Models/miku.pmx", MIKU);
    put(root.path(), "Models/avatar.vrm", AVATAR);
    put(root.path(), "Motions/dance.vmd", DANCE);
    let figure = root.path().join("Models/miku.pmx");
    let started = || {
        let catalog = Opened::new(Locations::new(root.path())).probed();
        [Shelf::Models, Shelf::Motions]
            .into_iter()
            .flat_map(|shelf| catalog.shelf(shelf).entries().to_vec())
            .map(|entry| (entry.name().to_string(), entry.details().clone()))
            .collect::<Vec<_>>()
    };
    let probed = started();
    assert!(
        probed
            .iter()
            .all(|(_, details)| matches!(details, Details::Model(_) | Details::Motion(_))),
        "{probed:?}"
    );

    let modified = std::fs::metadata(&figure)
        .and_then(|metadata| metadata.modified())
        .expect("a modification time");
    std::fs::write(&figure, vec![0; MIKU.len()]).expect("the figure overwritten");
    let cases = [
        (
            "the same size and time are not probed again",
            modified,
            true,
        ),
        (
            "a new modification time is probed again",
            modified + Duration::from_secs(1),
            false,
        ),
    ];
    for (case, time, remembered) in cases {
        set_modified(&figure, time);
        assert_eq!(started() == probed, remembered, "{case}");
    }
}

#[test]
fn unity_packages_list_each_model() {
    let root = tempfile::tempdir().expect("temporary folder");
    let package = unity_package(&[
        (
            "073d8599573ed9a48a3982060c287675",
            "Assets/Avatar/FBX/Avatar.fbx",
            MIKU,
        ),
        (
            "44d29e90cb1708f47a51a2b9c0cfa696",
            "Assets/Avatar/FBX/Avatar_Quest.fbx",
            MIKU,
        ),
        (
            "70bc2168e695d9b4d9238bba09a32bd5",
            "Assets/Avatar/Body.png",
            b"png",
        ),
    ]);
    put(root.path(), "Models/Avatar.unitypackage", &package);

    let catalog = Opened::new(Locations::new(root.path())).probed();

    assert_eq!(names(&catalog, Shelf::Models), ["Avatar", "Avatar_Quest"]);
    let members: Vec<Option<String>> = catalog
        .shelf(Shelf::Models)
        .entries()
        .iter()
        .map(|entry| entry.model_file().member().map(str::to_owned))
        .collect();
    assert_eq!(
        members,
        [
            Some("Assets/Avatar/FBX/Avatar.fbx".to_owned()),
            Some("Assets/Avatar/FBX/Avatar_Quest.fbx".to_owned()),
        ]
    );
    assert!(
        catalog
            .shelf(Shelf::Models)
            .entries()
            .iter()
            .all(|entry| entry.fit() == Fit::Fits)
    );
}

#[test]
fn models_list_each_outfit() {
    let root = tempfile::tempdir().expect("temporary folder");
    put(root.path(), "miku.pmx", MIKU);
    let source = ModelFile::new(root.path().join("miku.pmx"));
    let mut document = FromFile::new(&source, registry())
        .convert()
        .expect("the figure converts")
        .document;
    let models = root.path().join("Models");
    std::fs::create_dir_all(&models).expect("the shelf");
    document
        .save(models.join("one.rk3d"), Overwrite::Never)
        .expect("one outfit");
    let summer = Outfit {
        definition: OutfitDefinition::new("Summer"),
        ..Outfit::default()
    };
    document
        .outfits
        .insert(Key::new("summer").expect("a key"), summer);
    document
        .save(models.join("two.rk3d"), Overwrite::Never)
        .expect("two outfits");

    let catalog = Opened::new(Locations::new(root.path())).probed();

    assert_eq!(
        names(&catalog, Shelf::Models),
        ["one", "two \u{2013} Default", "two \u{2013} Summer"]
    );
    let shelf = catalog.shelf(Shelf::Models);
    assert!(shelf.entries().iter().all(|entry| entry.fit() == Fit::Fits));
    assert_eq!(shelf.entries()[2].model_file().member(), Some("summer"));
}

#[test]
fn details_outlive_a_start_without_their_folder() {
    let kept = tempfile::tempdir().expect("temporary folder");
    let other = tempfile::tempdir().expect("temporary folder");
    put(kept.path(), "Models/miku.pmx", MIKU);
    put(other.path(), "Motions/dance.vmd", DANCE);
    let figure = kept.path().join("Models/miku.pmx");
    let details = |root: &Path| {
        let catalog = Opened::new(Locations::new(root)).probed();
        catalog
            .shelf(Shelf::Models)
            .entries()
            .iter()
            .map(|entry| entry.details().clone())
            .collect::<Vec<_>>()
    };
    let probed = details(kept.path());
    assert!(
        matches!(probed.as_slice(), [Details::Model(_)]),
        "{probed:?}"
    );

    let modified = std::fs::metadata(&figure)
        .and_then(|metadata| metadata.modified())
        .expect("a modification time");
    std::fs::write(&figure, vec![0; MIKU.len()]).expect("the figure overwritten");
    set_modified(&figure, modified);
    Opened::new(Locations::new(other.path())).probed();

    assert_eq!(details(kept.path()), probed);
}

fn set_modified(path: &Path, time: SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(time))
        .expect("a modification time");
}

#[test]
fn library_reads_shelves_through_aliases() {
    let root = tempfile::tempdir().expect("temporary folder");
    put(root.path(), "Models/Miku/miku.pmx", MIKU);
    put(root.path(), "Models/Miku/tex/skin.png", b"png");
    put(root.path(), "motion/Dances/dance.vmd", DANCE);
    put(root.path(), "motion/Dances/walk.bvh", WALK);
    put(root.path(), "BackGround/hall.stl", &stl(2));
    put(root.path(), "Wave/song.wav", &wav(800));
    put(root.path(), "Wave/clip.mp4", b"a video is no library entry");
    put(
        root.path(),
        "Models/Miku/poster.webp",
        b"a picture is no library entry",
    );
    put(root.path(), "Camera/.hidden.vmd", &vmd(0, 0, 3, 90));
    put(root.path(), "loose.pmx", MIKU);
    put(root.path(), "Other/misc.pmx", MIKU);

    let opened = Opened::new(Locations::new(root.path()));
    let catalog = opened.probed();

    assert_eq!(names(&catalog, Shelf::Models), ["miku"]);
    assert_eq!(names(&catalog, Shelf::Motions), ["dance", "walk"]);
    assert_eq!(names(&catalog, Shelf::Stages), ["hall"]);
    assert_eq!(names(&catalog, Shelf::Music), ["song"]);
    assert!(catalog.shelf(Shelf::Cameras).entries().is_empty());
    assert_eq!(&*catalog.shelf(Shelf::Models).folders()[0], "Miku");
    assert_eq!(catalog.shelf(Shelf::Models).folders().len(), 1);
    assert_eq!(
        &*catalog.shelf(Shelf::Motions).entries()[0].folder().clone(),
        "Dances"
    );
    let song = &catalog.shelf(Shelf::Music).entries()[0];
    assert!(matches!(song.details(), Details::Sound(sound) if (sound.seconds - 0.1).abs() < 0.01));
    for shelf in Shelf::ALL {
        assert!(
            catalog
                .shelf(shelf)
                .entries()
                .iter()
                .all(|entry| entry.fit() == Fit::Fits)
        );
    }
}
