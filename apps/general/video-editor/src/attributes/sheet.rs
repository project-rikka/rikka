use rikka_app::prelude::*;
use rikka_widgets::{CheckState, column};
use video_editor_project::{Attribute, KeyFit};

use super::Pasting;
use crate::editor::VideoEditor;
use crate::view::STAGE;
use crate::wording;

const WIDTH: f32 = 400.0;
const LIST: f32 = 240.0;
const FITS: [KeyFit; 2] = [KeyFit::Maintain, KeyFit::Stretch];

pub(crate) fn sheet(pasting: &Pasting) -> Vec<Element> {
    let effects: Vec<Attribute> = pasting.effects().collect();
    let others: Vec<Attribute> = pasting.others().collect();
    let picked_effects = effects
        .iter()
        .filter(|attribute| pasting.picked.contains(attribute))
        .count();
    let every = match picked_effects {
        0 => CheckState::Unchecked,
        count if count == effects.len() => CheckState::Checked,
        _ => CheckState::Indeterminate,
    };
    let choice = |attribute: Attribute| {
        checkbox(pasting.picked.contains(&attribute))
            .control_size(ControlSize::Small)
            .label(text(wording::attribute(attribute, &pasting.from)))
            .on_toggle(move |editor: &mut VideoEditor, on: bool| {
                editor.tune_pasting(|pasting| pasting.pick(attribute, on));
            })
            .build()
    };
    let effect_rows: Vec<Element> = effects.iter().copied().map(choice).collect();
    let other_rows: Vec<Element> = others.iter().copied().map(choice).collect();
    let fit = FITS
        .iter()
        .position(|keys| *keys == pasting.keys)
        .unwrap_or(0);
    let body = column! {
        scrollable(
            column! {
                if !effects.is_empty() {
                    checkbox(every)
                        .control_size(ControlSize::Small)
                        .label(text(tr!("video-editor.panel.effects")).semibold())
                        .on_toggle(|editor: &mut VideoEditor, on: bool| {
                            editor.tune_pasting(|pasting| pasting.pick_effects(on));
                        });
                    column_of(effect_rows)
                        .gap(Space::SNUG)
                        .padding(Inset::edges(Space::NONE, Space::NONE, Space::NONE, Space::ROOMY))
                        .fill_width();
                }
                column_of(other_rows).gap(Space::SNUG).fill_width();
            }
            .gap(Space::NORMAL)
            .fill_width(),
        )
        .max_height(LIST)
        .fill_width();
        field(
            tr!("video-editor.attributes.keys"),
            segmented(fit)
                .segments(FITS.map(wording::key_fit))
                .control_size(ControlSize::Small)
                .on_select(|editor: &mut VideoEditor, at: usize| {
                    editor.tune_pasting(|pasting| pasting.keys = FITS[at]);
                })
                .fill_width(),
        );
    }
    .gap(Space::ROOMY)
    .fill_width();
    dialog(tr!("video-editor.attributes.title"), body)
        .summary(tr!(
            "video-editor.attributes.onto",
            count = pasting.onto.len()
        ))
        .cancel(
            tr!("video-editor.attributes.cancel"),
            VideoEditor::close_pasting,
        )
        .accept(
            tr!("video-editor.attributes.paste"),
            VideoEditor::paste_picked,
        )
        .ready(!pasting.picked.is_empty())
        .width(WIDTH)
        .keyed("video-editor-attributes")
        .centered_on(STAGE)
        .with_scrim()
}
