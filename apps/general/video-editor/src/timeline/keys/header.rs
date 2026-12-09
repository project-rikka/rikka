use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use video_editor_project::{Clip, KeyRef};

use super::names::{Name, Names};
use super::outline::{Outline, SUMMARY};
use crate::command::Command;
use crate::controls::{glyph_button, toggle};
use crate::editor::{Plot, VideoEditor};
use crate::wording;

const GLYPH: f32 = 16.0;

fn names(clip: &Clip, outline: &Outline) -> Vec<Name> {
    outline
        .properties
        .iter()
        .map(|property| Name {
            property: property.clone(),
            label: wording::property(property, clip).to_string(),
            keys: clip
                .channel(property)
                .map(|channel| {
                    channel
                        .frames()
                        .into_iter()
                        .map(|local| KeyRef::new(property.clone(), clip.start() + local))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect()
}

pub(crate) fn header(editor: &VideoEditor, outline: Outline, width: f32) -> Element {
    let keyframing = editor.keyframing();
    let graph = keyframing.is_graph();
    let speed = keyframing.plot() == Plot::Speed;
    let flipped = match speed {
        true => Plot::Value,
        false => Plot::Speed,
    };
    let listed = editor
        .selected_animated()
        .map(|clip| names(clip, &outline))
        .unwrap_or_default();
    let bar = row! {
        text(tr!("video-editor.keys.summary"))
            .caption()
            .no_wrap()
            .grow(1.0)
            .shrink(1.0);
        if graph {
            toggle(MaterialSymbol::SPEED, GLYPH, speed, move |editor: &mut VideoEditor| {
                editor.set_plot(flipped)
            })
            .tooltip(tr!("video-editor.keys.speed_graph"));
            glyph_button(MaterialSymbol::FIT_SCREEN, GLYPH)
                .ghost()
                .on_press(VideoEditor::fit_keys)
                .tooltip(tr!("video-editor.keys.fit"));
        }
        toggle(MaterialSymbol::SHOW_CHART, GLYPH, graph, VideoEditor::toggle_graph)
            .tooltip(Command::GraphEditor.tooltip());
    }
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::NONE))
    .height(SUMMARY)
    .fill_width();
    let names = Names {
        outline,
        names: listed,
        picked: editor.picked_keys(),
        plotted: std::sync::Arc::clone(keyframing.plotted()),
    };
    column! {
        bar;
        names.build().fill_width();
    }
    .background(palette().surface)
    .width(width)
    .build()
}
