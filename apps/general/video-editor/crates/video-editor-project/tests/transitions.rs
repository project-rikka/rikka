use crate::support::{applied, clip, film, imported};
use video_editor_project::{Edit, EditPoint, Project, Transition, TransitionKind};

fn dissolve(project: &Project) -> Transition {
    Transition::new(TransitionKind::CrossDissolve, project.rate())
}

fn transited(project: &Project, edit_points: Vec<EditPoint>, transition: Transition) -> Project {
    applied(
        project,
        Edit::Transitions {
            edit_points,
            transition: Some(transition),
        },
    )
}

#[test]
fn transition_spans_both_clips_at_cut() {
    let (project, ids) = imported(vec![film("a", 4), film("b", 4)]);
    let transition = dissolve(&project);
    assert_eq!(transition.length(), 18);

    let project = transited(&project, vec![EditPoint::tail(ids[0])], transition);

    let transition_span = project
        .transition_span(EditPoint::tail(ids[0]))
        .expect("a passage");
    assert_eq!(transition_span.edit_point, EditPoint::head(ids[1]));
    assert_eq!(transition_span.out.map(|clip| clip.id()), Some(ids[0]));
    assert_eq!(transition_span.into.map(|clip| clip.id()), Some(ids[1]));
    assert_eq!(transition_span.cut, 100);
    assert_eq!(transition_span.span, 91..109);
    assert_eq!(
        project
            .transition_span_at(0, 95)
            .map(|transition_span| transition_span.edit_point),
        Some(EditPoint::head(ids[1]))
    );
    assert!(project.transition_span_at(0, 120).is_none());
    assert!(clip(&project, ids[0]).transitions().is_empty());
}

#[test]
fn transition_span_at_agrees_with_every_span() {
    let (project, ids) = imported(vec![film("a", 4), film("b", 1), film("c", 4)]);
    let transition = dissolve(&project);
    let edit_points = vec![
        EditPoint::head(ids[0]),
        EditPoint::tail(ids[0]),
        EditPoint::tail(ids[1]),
        EditPoint::tail(ids[2]),
    ];
    let project = transited(&project, edit_points, transition);
    let spans = project.transition_spans(0);
    assert_eq!(spans.len(), 4);

    for frame in -5..project.end() + 5 {
        let covering = spans.iter().find(|span| span.covers(frame));
        assert_eq!(
            project.transition_span_at(0, frame).as_ref(),
            covering,
            "frame {frame}"
        );
    }
    for span in &spans {
        assert_eq!(
            project.transition_span(span.edit_point).as_ref(),
            Some(span)
        );
    }
}
