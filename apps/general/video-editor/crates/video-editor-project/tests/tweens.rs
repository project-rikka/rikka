use crate::support::{applied, clip, inserted, near, redrawn, square};
use rikka_keyframe::{Ease, Easing, Family};
use video_editor_project::{
    Appearance, Document, EXTENSION, Edit, Graphic, Placement, PlacementField, Project, Property,
    TweenChange, Value, save,
};

fn tweened() -> (Project, video_editor_project::ClipId) {
    let (project, id) = inserted(&Project::new(), square(10.0), 0, 61);
    (tween(&project, id, TweenChange::On), id)
}

fn tween(project: &Project, id: video_editor_project::ClipId, change: TweenChange) -> Project {
    applied(project, Edit::Tween { clip: id, change })
}

fn placed(
    project: &Project,
    id: video_editor_project::ClipId,
    at: i64,
    change: impl FnOnce(&mut Placement),
) -> Project {
    let subject = clip(project, id);
    let mut placement = subject.placement_at(at);
    change(&mut placement);
    let art = subject.art_at(at).expect("a graphic");
    redrawn(
        project,
        id,
        Appearance::Graphic(Graphic { placement, art }),
        at,
    )
}

fn travelling() -> (Project, video_editor_project::ClipId) {
    let (project, id) = tweened();
    let project = placed(&project, id, 60, |placement| placement.x = 200.0);
    (project, id)
}

#[test]
fn tween_rotation_keeps_whole_turns() {
    let (project, id) = tweened();
    let project = placed(&project, id, 60, |placement| placement.rotation = 170.0);

    let project = placed(&project, id, 30, |placement| placement.rotation += 20.0);

    let rotation = clip(&project, id)
        .channel(&Property::Placement(PlacementField::Rotation))
        .expect("a turning track");
    let turned = |at: i64| rotation.value(at).and_then(Value::scalar).expect("a key");
    assert!(near(turned(0), 20.0, 1e-3));
    assert!(near(turned(60), 190.0, 1e-3));
}

#[test]
fn tween_round_trips_through_file() {
    let (project, id) = travelling();
    let project = tween(
        &project,
        id,
        TweenChange::Ease(Easing::new(Family::Bounce, Ease::Out)),
    );
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join(format!("moving.{EXTENSION}"));

    save(&project, &path).expect("saving");

    let document = Document::open(&path).expect("opening");
    assert_eq!(
        clip(document.project(), id).tween(),
        clip(&project, id).tween()
    );
}
