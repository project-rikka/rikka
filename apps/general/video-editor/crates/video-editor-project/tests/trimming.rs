use video_editor_project::{Edit, Error, Project};

use crate::support::{applied, clips_on, film, imported};

fn spans(project: &Project, layer: usize) -> Vec<(i64, i64)> {
    clips_on(project, layer)
        .iter()
        .map(|clip| (clip.start(), clip.end()))
        .collect()
}

#[test]
fn extract_closes_gap_on_unlocked_layers() {
    let (project, _) = imported(vec![film("a", 4), film("b", 4)]);

    let extracted = applied(&project, Edit::Extract(90..110));

    assert_eq!(spans(&extracted, 0), vec![(0, 90), (90, 180)]);
    assert_eq!(extracted.end(), 180);
    assert!(matches!(
        project.apply(&Edit::Extract(10..10)),
        Err(Error::NothingToTrim)
    ));
}
