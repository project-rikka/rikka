mod appearing;
mod flags;
mod headers;
pub(crate) mod keys;
pub(crate) mod lanes;
mod marker_editor;
mod markers;
mod playhead;
mod rows;
mod ruler;
mod scale;
mod scrollbar;
mod sizing;
mod snapping;
mod toolbar;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};

pub(crate) use scale::Scale;

use crate::caption::{effect_menu, transition_menu};
use crate::command::Command;
use crate::controls::corner;
use crate::editor::{Pointing, VideoEditor};
use crate::tool::Tool;
use crate::wording;
use keys::Outline;
use lanes::{Disclosure, Lanes};
use playhead::playhead;
use rows::Rows;
use ruler::Ruler;
use scrollbar::Scrollbar;

const MENU_PIN: &str = "video-editor-menu-pin";

pub(crate) fn timeline(editor: &VideoEditor) -> impl View {
    let project = editor.project();
    let outline = editor
        .opened_clip()
        .and_then(|clip| Outline::for_clip(project, clip, editor.keyframing().is_graph()));
    let rows = Rows::layout(project, editor.resizing());
    let rows = match &outline {
        Some(outline) => rows.with_expanded(outline.layer, outline.height()),
        None => rows,
    };
    let top = row! {
        corner(headers::WIDTH, ruler::HEIGHT);
        Ruler {
            project: project.clone(),
            live: editor.live().clone(),
            scale: editor.scale().clone(),
        }
        .build()
        .keyed(ruler::KEY)
        .grow(1.0);
    }
    .fill_width();
    let lanes = Lanes {
        project: project.clone(),
        rows: rows.clone(),
        selected: editor.selected().clone(),
        edit_point: editor.selected_edit_point(),
        offline: editor.offline().clone(),
        snapping: editor.snapping(),
        trimmer: editor.trimmer(),
        scale: editor.scale().clone(),
        transport: editor.transport().clone(),
        disclosure: editor.selected_animated().map(|clip| Disclosure {
            clip: clip.id(),
            open: editor.keyframing().is_open(),
        }),
        media_previews: editor.media_previews().clone(),
        display: editor.display(),
        live: editor.live().clone(),
    };
    let opening = rows.opening().map(|opening| opening.top);
    let keyed = outline.clone().zip(opening);
    let field = column! {
        lanes.build().keyed(lanes::KEY).fill_width();
        if let Some((outline, top)) = keyed {
            keys::keys(editor, outline, top)
                .position(0.0, top)
                .fill_width()
                .transition(fade());
        }
        keys::pin(editor);
        if let Some(pointing) = editor.pointing() {
            container(spacer())
                .size(0.0, 0.0)
                .position(pointing.at.x, pointing.at.y)
                .build()
                .keyed(MENU_PIN);
        }
    }
    .grow(1.0);
    let body = scrollable(
        row! {
            headers::headers(
                project,
                &rows,
                outline.map(|outline| {
                    keys::header(editor, outline, headers::WIDTH)
                        .keyed(keys::HEADER)
                        .transition(fade())
                }),
            );
            field;
        }
        .fill_width(),
    )
    .grow(1.0)
    .fill_width();
    let overlay = playhead(editor.scale(), editor.transport(), headers::WIDTH);
    column! {
        toolbar::bar(editor);
        column! {
            top;
            body;
            overlay.build().position(0.0, 0.0).fill();
        }
        .grow(1.0)
        .fill_width();
        row! {
            corner(headers::WIDTH, scrollbar::HEIGHT);
            Scrollbar {
                scale: editor.scale().clone(),
            }
            .build()
            .grow(1.0);
        }
        .fill_width();
        if let Some(pointing) = editor.pointing() {
            menu_at(editor, *pointing);
        }
        keys::context_menu(editor);
        if let Some(marker) = marker_editor::view(editor) {
            marker;
        }
    }
    .background(palette().background)
    .fill()
}

fn menu_at(editor: &VideoEditor, pointing: Pointing) -> Element {
    let entry = |command: Command| command.entry(editor);
    let Pointing { frame, layer, .. } = pointing;
    let range = editor.range_shape();
    let mut adding: Vec<MenuItem> = Tool::made()
        .map(|tool| {
            menu_item(wording::tool_name(tool))
                .on_press(move |editor: &mut VideoEditor| editor.add_at(tool, frame, layer))
        })
        .collect();
    adding.extend([
        menu_separator(),
        menu_item(wording::command(Command::AddRange)).on_press(move |editor: &mut VideoEditor| {
            editor.add_range_at(Some(range), frame, layer)
        }),
        menu_item(wording::command(Command::AddWhole))
            .on_press(move |editor: &mut VideoEditor| editor.add_range_at(None, frame, layer)),
        menu_item(wording::command(Command::AddCamera))
            .on_press(move |editor: &mut VideoEditor| editor.add_camera_at(frame, layer)),
    ]);
    menu()
        .items([
            menu_item(tr!("video-editor.menu.add_item")).items(adding),
            effect_menu(editor),
            transition_menu(editor),
            menu_separator(),
            entry(Command::Split),
            menu_separator(),
            entry(Command::Cut),
            entry(Command::Copy),
            menu_item(crate::wording::command(Command::Paste))
                .enabled(editor.can_paste())
                .on_press(move |editor: &mut VideoEditor| editor.paste_at(frame, layer)),
            entry(Command::PasteAttributes),
            entry(Command::PasteEffects),
            menu_separator(),
            entry(Command::Delete),
            entry(Command::RippleDelete),
            entry(Command::RemoveEffects),
            menu_separator(),
            entry(Command::ReplaceMedia),
            entry(Command::RelinkMedia),
        ])
        .on_activate(|editor: &mut VideoEditor, _: usize| editor.close_menu())
        .on_dismiss(VideoEditor::close_menu)
        .build()
        .keyed(("video-editor-menu", pointing.layer, pointing.frame))
        .anchored(Anchor::within(MENU_PIN, Point::ZERO))
}
