use rikka_app::prelude::*;
use rikka_ui::{Accept, DragAction, DragOffer};
use rikka_widgets::{column, row};

use crate::command::Command;
use crate::editor::VideoEditor;
use crate::{attributes, export, monitor, panel, reformat, relink, status, timeline};

pub(crate) const URI_LIST: &str = "text/uri-list";
pub(crate) const STAGE: &str = "video-editor-stage";

pub(crate) fn view(editor: &VideoEditor) -> impl View {
    let ratio = editor.ratio().clone();
    let upper = row! {
        container(monitor::monitor(editor)).grow(1.0).fill_height();
        rule_upright();
        component(|editor: &VideoEditor| editor, panel::panel);
    }
    .fill();
    let studio = split(
        Axis::Vertical,
        editor.ratio().first(),
        upper,
        timeline::timeline(editor),
    )
    .on_resize(move |share: f32| {
        ratio.set(share);
        skip_view();
    })
    .grow(1.0)
    .fill_width();
    let notice = collapsible(editor.notice().map(|notice| {
        banner(notice.clone()).on_dismiss(
            tr!("video-editor.notice.dismiss"),
            VideoEditor::dismiss_notice,
        )
    }))
    .fill_width();
    let body = column! {
        notice;
        studio;
        status::status(editor);
    }
    .fill();
    let shortcuts = shortcuts(body, Command::pressed, Command::enabled, Command::run)
        .standard(Command::from_standard)
        .paused(editor.is_modal());

    let mut layers = vec![
        drop_zone(shortcuts)
            .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
            .on_drop(|offer: DragOffer, _: DragAction| VideoEditor::dropped(offer, None))
            .content_first(true)
            .fill()
            .build()
            .keyed(STAGE),
    ];
    layers.extend(export::view(editor));
    if let Some(reformatting) = editor.reformatting() {
        layers.extend(reformat::sheet(reformatting));
    }
    if let Some(relinking) = editor.relinking() {
        layers.extend(relink::sheet(relinking));
    }
    if let Some(pasting) = editor.pasting() {
        layers.extend(attributes::sheet(pasting));
    }
    if let Some(prompt) = editor.unsaved_prompt() {
        layers.extend(
            unsaved_prompt(&editor.name(), prompt.is_saving(), VideoEditor::answer)
                .keyed(("video-editor-unsaved", 0))
                .centered_on(STAGE)
                .with_scrim(),
        );
    }
    column_of(layers).fill()
}
