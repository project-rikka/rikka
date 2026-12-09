use video_editor_project::{
    Appearance, ClipId, Document, EXTENSION, Fade, FadeShape, KeyChange, MixField, Project,
    Property, Treatment, save,
};

use crate::support::{clip, film, imported, keyed, redrawn};

const VOLUME: Property = Property::Mix(MixField::Volume);

fn treated(project: &Project, id: ClipId, change: impl FnOnce(&mut Treatment)) -> Project {
    let mut treatment = clip(project, id).treatment_at(0).expect("footage");
    change(&mut treatment);
    redrawn(project, id, Appearance::Footage(treatment), 0)
}

#[test]
fn audio_keys_and_fades_round_trip() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join(format!("sound.{EXTENSION}"));
    let (project, ids) = imported(vec![film("talk", 4)]);
    let project = keyed(&project, ids[0], VOLUME, KeyChange::Add { at: 5 });
    let project = keyed(
        &project,
        ids[0],
        Property::Mix(MixField::Pan),
        KeyChange::Add { at: 30 },
    );
    let project = treated(&project, ids[0], |treatment| {
        treatment.mix.fade_out = Fade {
            length: 15,
            shape: FadeShape::SCurve,
        };
    });

    save(&project, &path).expect("saving");
    let document = Document::open(&path).expect("opening");

    assert_eq!(**document.project(), project);
    assert!(clip(document.project(), ids[0]).is_keyed(&VOLUME));
}
