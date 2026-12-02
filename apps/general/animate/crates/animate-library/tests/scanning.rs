use animate_library::{Details, Fit, Locations, Shelf};

use crate::support::{DANCE, MIKU, Opened, names, put, stl, vmd, wav};

#[test]
fn library_reads_shelves_through_aliases() {
    let root = tempfile::tempdir().expect("temporary folder");
    put(root.path(), "Models/Miku/miku.pmx", MIKU);
    put(root.path(), "Models/Miku/tex/skin.png", b"png");
    put(root.path(), "motion/Dances/dance.vmd", DANCE);
    put(root.path(), "BackGround/hall.stl", &stl(2));
    put(root.path(), "Wave/song.wav", &wav(800));
    put(root.path(), "Camera/.hidden.vmd", &vmd(0, 0, 3, 90));
    put(root.path(), "loose.pmx", MIKU);
    put(root.path(), "Other/misc.pmx", MIKU);

    let opened = Opened::new(Locations::new(root.path()));
    let catalog = opened.probed();

    assert_eq!(names(&catalog, Shelf::Models), ["miku"]);
    assert_eq!(names(&catalog, Shelf::Motions), ["dance"]);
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
