use rikka_figure::{Band, Lettering, Look, Pen, Shadow, Shape, TextAlign};
use rikka_types::{Color, Point as Point2};
use video_editor_project::*;

use crate::support::{film, imported, song};

fn placed(project: &Project, media: Vec<Media>, at: i64, layer: usize) -> (Project, Vec<ClipId>) {
    let (project, applied) = project
        .apply(&Edit::Place { media, at, layer })
        .expect("placing");
    (project, applied.selected.expect("the placed clips"))
}

#[test]
fn project_round_trips_through_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join(format!("story.{EXTENSION}"));
    let (project, clips) = imported(vec![film("a", 4), song("b", 2)]);
    let (project, _) = project
        .apply(&Edit::Split {
            clips: vec![clips[0]],
            at: 30,
        })
        .and_then(|(project, _)| {
            project.apply(&Edit::Move {
                clips: vec![clips[1]],
                by: 5,
                across: 3,
            })
        })
        .and_then(|(project, _)| {
            project.apply(&Edit::Mark {
                point: Point::In,
                at: 12,
            })
        })
        .expect("editing");

    save(&project, &path).expect("saving");
    let document = Document::open(&path).expect("opening");

    assert_eq!(**document.project(), project);
    assert_eq!(document.path(), Some(path.as_path()));
    assert!(!document.is_modified());
    let (grown, applied) = placed(document.project(), vec![song("c", 1)], 0, 0);
    let fresh = applied[0];
    assert!(
        grown.clips().filter(|(_, clip)| clip.id() == fresh).count() == 1
            && !project.clips().any(|(_, clip)| clip.id() == fresh)
    );
}

#[test]
fn save_keeps_permissions_and_symlink() {
    use std::os::unix::fs::PermissionsExt;

    let folder = tempfile::tempdir().expect("a folder");
    let real = folder.path().join(format!("real.{EXTENSION}"));
    let link = folder.path().join(format!("link.{EXTENSION}"));
    let (project, _) = imported(vec![film("a", 4)]);
    save(&project, &real).expect("saving");
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).expect("permissions");
    std::os::unix::fs::symlink(&real, &link).expect("a symlink");

    save(&Project::new(), &link).expect("saving through the link");

    let linked = std::fs::symlink_metadata(&link).expect("the link");
    assert!(linked.file_type().is_symlink());
    let permissions = std::fs::metadata(&real).expect("the file").permissions();
    assert_eq!(permissions.mode() & 0o777, 0o640);
    assert_eq!(
        **Document::open(&real).expect("opening").project(),
        Project::new()
    );
}

#[test]
fn non_project_files_are_rejected() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("odd.rcut");

    std::fs::write(&path, "{\"format\":\"rikka-cut\",\"version\":10}").expect("writing");
    assert!(matches!(
        Document::open(&path),
        Err(Error::File(rikka_file_format::Error::Decode(
            rikka_file_format::DecodeError::Version { found: 10, .. }
        )))
    ));

    std::fs::write(&path, "{\"format\":\"other\",\"version\":1}").expect("writing");
    assert!(matches!(
        Document::open(&path),
        Err(Error::File(rikka_file_format::Error::Decode(
            rikka_file_format::DecodeError::Foreign { .. }
        )))
    ));

    let (project, _) = imported(vec![film("a", 4)]);
    save(&project, &path).expect("saving");
    let text = std::fs::read_to_string(&path).expect("reading");
    let broken = text.replacen("\"start\": 0", "\"start\": -5", 1);
    std::fs::write(&path, broken).expect("writing");
    assert!(matches!(Document::open(&path), Err(Error::Damaged { .. })));
}

fn inserted(project: &Project, graphic: Graphic, at: i64, layer: usize) -> (Project, ClipId) {
    let (project, applied) = project
        .apply(&Edit::Insert {
            item: graphic.into(),
            at,
            length: 50,
            layer,
        })
        .expect("inserting");
    (project, applied.selected.expect("the inserted item")[0])
}

#[test]
fn graphics_round_trip_through_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("captions.rcut");
    let (project, _) = imported(vec![film("beach", 4)]);
    let mut lettering = Lettering {
        text: "字幕".into(),
        size: 64.0,
        outlines: vec![Pen::new(Color::BLACK, 6.0), Pen::new(Color::WHITE, 3.0)],
        shadow: Some(Shadow {
            color: Color::rgba(0.0, 0.0, 0.0, 0.5),
            offset: Point2::new(4.0, 4.0),
            blur: 6.0,
        }),
        band: Some(Band {
            color: Color::rgba(0.1, 0.1, 0.1, 0.8),
            padding: 12.0,
            radius: 8.0,
        }),
        ..Lettering::default()
    };
    lettering.align = TextAlign::Center;
    let (project, _) = inserted(&project, Graphic::new(Art::text(lettering)), 0, 1);
    let (project, _) = inserted(
        &project,
        Graphic::new(Art::Shape {
            shape: Shape::Star {
                points: 7,
                depth: 0.4,
            },
            width: 80.0,
            height: 60.0,
            look: Look {
                fill: None,
                outline: Some(Pen::new(Color::rgb(1.0, 0.0, 0.0), 5.0)),
            },
        })
        .with_placement(Placement {
            x: -120.0,
            y: 40.0,
            zoom: 1.5,
            rotation: 30.0,
            opacity: 0.5,
            ..Placement::default()
        }),
        20,
        2,
    );

    save(&project, &path).expect("saving");
    let document = Document::open(&path).expect("opening");

    assert_eq!(**document.project(), project);
}
