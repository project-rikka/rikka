use crate::support::{clip, close, inserted, keyed, redrawn, square};
use video_editor_project::{Appearance, KeyChange, PlacementField, Project, Property, Value};

#[test]
fn keyed_rotation_keeps_direction() {
    let (project, id) = inserted(&Project::new(), square(100.0), 0, 50);
    let rotation = Property::Placement(PlacementField::Rotation);
    let project = keyed(&project, id, rotation.clone(), KeyChange::Add { at: 0 });
    let turn = |project: &Project, frame: i64, degrees: f32| {
        let visual = project.visual(clip(project, id), frame).expect("a visual");
        let mut graphic = visual.graphic().expect("a graphic").clone();
        graphic.placement.rotation = (graphic.placement.rotation + degrees).rem_euclid(360.0);
        redrawn(project, id, Appearance::Graphic(graphic.checked()), frame)
    };

    let project = turn(&project, 10, 170.0);
    let project = turn(&project, 10, 30.0);

    let channel = clip(&project, id).channel(&rotation).expect("a track");
    assert_eq!(channel.value(10), Some(Value::Scalar(200.0)));
    let halfway = project.visual(clip(&project, id), 5).expect("a visual");
    assert!(close(halfway.placement().rotation, 100.0));
}
