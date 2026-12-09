use rikka_app::prelude::*;
use video_editor_project::{Clip, Tween};

use super::rows::{easing_row, group_with};
use crate::editor::{Endpoint, VideoEditor};

const EASING: &str = "video-editor-tween-easing";

pub(crate) fn tween(clip: &Clip, frame: i64) -> impl View {
    let tween = clip.tween();
    let moving = switch(tween.is_some())
        .control_size(ControlSize::Small)
        .enabled(clip.can_tween())
        .on_toggle(|editor: &mut VideoEditor, on: bool| {
            motion::reshape();
            editor.set_tween(on);
        })
        .build();
    let rows = match tween {
        Some(tween) => vec![
            motion::unfold("video-editor-endpoints", endpoints(&tween, frame)),
            motion::unfold(
                "video-editor-easing",
                easing_row(
                    tr!("video-editor.tween.easing"),
                    (EASING, clip.id()),
                    tween.easing,
                    |editor: &mut VideoEditor, anchor: Anchor| editor.open_tween_easing(anchor),
                ),
            ),
            motion::unfold(
                "video-editor-reverse",
                button(text(tr!("video-editor.tween.reverse")).no_wrap())
                    .small()
                    .ghost()
                    .focusless()
                    .on_press(VideoEditor::reverse_tween)
                    .fill_width(),
            ),
        ],
        None => Vec::new(),
    };
    group_with(tr!("video-editor.tween.group"), Some(moving), rows)
}

fn endpoints(tween: &Tween, frame: i64) -> Element {
    let buttons = Endpoint::ALL.map(|endpoint| {
        let label = match endpoint {
            Endpoint::Start => tr!("video-editor.tween.start"),
            Endpoint::End => tr!("video-editor.tween.end"),
        };
        let button = button(text(label).no_wrap())
            .small()
            .focusless()
            .on_press(move |editor: &mut VideoEditor| editor.go_to_endpoint(endpoint));
        match endpoint.frame(tween) == frame {
            true => button.secondary(),
            false => button.ghost(),
        }
        .grow(1.0)
        .build()
    });
    row_of(buttons).gap(Space::SNUG).fill_width().build()
}
