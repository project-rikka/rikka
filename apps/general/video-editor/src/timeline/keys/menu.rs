use rikka_app::prelude::*;
use rikka_keyframe::{Ease, Easing, Family};
use rikka_timeline::{ease_label, family_label};
use video_editor_project::Interpolation;

use crate::command::Command;
use crate::editor::{Popup, VideoEditor};
use crate::wording;

const PIN: &str = "video-editor-key-pin";

fn shared(editor: &VideoEditor) -> Option<Interpolation> {
    let clip = editor.selected_animated()?;
    let picked = editor.picked_keys();
    let mut interpolations = picked.iter().map(|key| clip.interpolation(key));
    let first = interpolations.next()??;
    interpolations
        .all(|other| other == Some(first))
        .then_some(first)
}

fn anchor() -> Anchor {
    Anchor::new(PIN, AnchorEdge::BelowStart)
}

pub(crate) fn pin(editor: &VideoEditor) -> Option<Element> {
    let at = editor.keyframing().pin()?;
    let picking =
        matches!(editor.popup(), Some(Popup::Easing(picking)) if picking.anchor == anchor());
    (editor.keyframing().menu().is_some() || picking).then(|| {
        container(spacer())
            .size(0.0, 0.0)
            .position(at.x, at.y)
            .build()
            .keyed(PIN)
    })
}

pub(crate) fn context_menu(editor: &VideoEditor) -> Option<Element> {
    editor.keyframing().menu()?;
    if editor.pointing().is_some() {
        return None;
    }
    let current = shared(editor);
    let entry = |interpolation: Interpolation, label: Label| {
        Command::Interpolate(interpolation)
            .entry_named(label, editor)
            .selected(current == Some(interpolation))
    };
    let named =
        |interpolation: Interpolation| entry(interpolation, wording::interpolation(interpolation));
    let curves = Family::ALL
        .into_iter()
        .filter(|curve| *curve != Family::Linear)
        .map(|curve| {
            menu_item(family_label(curve)).items(Ease::ALL.map(|ease| {
                entry(
                    Interpolation::Preset(Easing::new(curve, ease)),
                    ease_label(ease),
                )
            }))
        });
    let mut items = vec![menu_header(tr!("video-editor.keys.interpolation"))];
    items.extend(Interpolation::PLAIN.map(named));
    items.push(menu_separator());
    items.extend(Interpolation::EASY.map(named));
    items.push(menu_separator());
    items.push(menu_item(tr!("video-editor.keys.curves")).items(curves));
    items.push(
        menu_item(tr!("video-editor.keys.edit_curve"))
            .enabled(!editor.picked_keys().is_empty())
            .on_press(|editor: &mut VideoEditor| editor.edit_key_curve(anchor())),
    );
    items.push(menu_separator());
    items.push(Command::Copy.entry(editor));
    items.push(Command::Delete.entry(editor));
    Some(
        menu()
            .items(items)
            .on_activate(|editor: &mut VideoEditor, _: usize| editor.close_key_menu())
            .on_dismiss(VideoEditor::close_key_menu)
            .build()
            .keyed("video-editor-key-menu")
            .anchored(Anchor::within(PIN, Point::ZERO)),
    )
}
