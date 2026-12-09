use std::collections::BTreeMap;

use crate::support::{applied, imported, inserted, song, square};
use rikka_effects::Kind;
use video_editor_project::{
    Attribute, ClipId, Edit, EffectSlot, Error, Key, KeyFit, Piece, Project, Switch, Track,
};

fn growing_blur() -> EffectSlot {
    EffectSlot {
        tracks: BTreeMap::from([(
            "radius".to_owned(),
            Track::new([Key::new(0, 2.0), Key::new(10, 12.0)]),
        )]),
        ..EffectSlot::new(Kind::GaussianBlur.default_effect())
    }
}

fn copied(project: &Project, id: ClipId) -> Box<Piece> {
    let [piece] = &project.pieces(&[id])[..] else {
        panic!("one piece");
    };
    Box::new(piece.clone())
}

fn pasted(
    project: &Project,
    from: ClipId,
    onto: ClipId,
    attributes: Vec<Attribute>,
    keys: KeyFit,
) -> Result<Project, Error> {
    project
        .apply(&Edit::PasteAttributes {
            from: copied(project, from),
            onto: vec![onto],
            attributes,
            keys,
        })
        .map(|(project, _)| project)
}

fn two_squares() -> (Project, ClipId, ClipId) {
    let (project, source) = inserted(&Project::new(), square(10.0), 0, 41);
    let project = applied(
        &project,
        Edit::Effects {
            clip: source,
            effects: vec![growing_blur()],
        },
    );
    let (project, target) = inserted(&project, square(20.0), 100, 81);
    let project = applied(
        &project,
        Edit::Effects {
            clip: target,
            effects: vec![EffectSlot::new(Kind::Mosaic.default_effect())],
        },
    );
    (project, source, target)
}

#[test]
fn unfit_and_locked_pastes_are_refused() {
    let (project, clips) = imported(vec![song("tune", 4)]);
    let (project, shape) = inserted(&project, square(10.0), 0, 20);
    let refused = pasted(
        &project,
        clips[0],
        shape,
        vec![Attribute::Sound],
        KeyFit::Maintain,
    );
    assert!(matches!(refused, Err(Error::NothingToPaste)));

    let (project, source, target) = two_squares();
    let (layer, _) = project.locate(target).expect("there");
    let locked = applied(
        &project,
        Edit::Set {
            layer,
            switch: Switch::Locked,
            on: true,
        },
    );
    let refused = pasted(
        &locked,
        source,
        target,
        vec![Attribute::Effect(0)],
        KeyFit::Maintain,
    );
    assert!(matches!(refused, Err(Error::Locked)));
}
