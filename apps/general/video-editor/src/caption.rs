use rikka_app::prelude::*;
use rikka_effects::Family;
use rikka_waveform::Scale;
use rikka_widgets::row;
use video_editor_filmstrip::Mode;
use video_editor_project::{Height, TransitionFamily};

use crate::command::Command;
use crate::editor::{EditDirection, VideoEditor};
use crate::quality::Quality;
use crate::tool::Tool;
use crate::transport::Direction;
use crate::trimmer::Trimmer;
use crate::wording;

const GLYPH: f32 = 18.0;

pub(crate) fn bar(editor: &VideoEditor) -> Option<CaptionBar> {
    let leading = row! {
        icon(MaterialSymbol::MOVIE_EDIT)
            .extent(Length::px(GLYPH))
            .color(palette().accent);
        menus(editor);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center);
    Some(caption().leading(leading).into())
}

fn menus(editor: &VideoEditor) -> MenuBar {
    let entry = |command: Command| command.entry(editor);
    let undo = match editor.document().undoable() {
        Some(action) => tr!(
            "video-editor.command.undo_action",
            action = &wording::action(action).to_string()
        ),
        None => wording::command(Command::Undo),
    };
    let redo = match editor.document().redoable() {
        Some(action) => tr!(
            "video-editor.command.redo_action",
            action = &wording::action(action).to_string()
        ),
        None => wording::command(Command::Redo),
    };
    menu_bar()
        .menu(
            tr!("video-editor.menu.file"),
            [
                entry(Command::New),
                entry(Command::Open),
                menu_separator(),
                entry(Command::Import),
                entry(Command::RelinkMedia),
                menu_separator(),
                entry(Command::Save),
                entry(Command::SaveAs),
                menu_separator(),
                entry(Command::ProjectSettings),
                menu_separator(),
                entry(Command::Export),
                entry(Command::ExportFrame),
                menu_separator(),
                entry(Command::Quit),
            ],
        )
        .menu(
            tr!("video-editor.menu.edit"),
            [
                Command::Undo.entry_named(undo, editor),
                Command::Redo.entry_named(redo, editor),
                menu_separator(),
                entry(Command::Cut),
                entry(Command::Copy),
                entry(Command::Paste),
                entry(Command::PasteAttributes),
                entry(Command::PasteEffects),
                entry(Command::Delete),
                entry(Command::RippleDelete),
                entry(Command::RemoveEffects),
                menu_separator(),
                entry(Command::ReplaceMedia),
                menu_separator(),
                entry(Command::Split),
                trimming(editor),
                menu_separator(),
                entry(Command::SelectAll),
                entry(Command::Deselect),
                menu_separator(),
                entry(Command::Snapping).selected(editor.snapping()),
            ],
        )
        .menu(tr!("video-editor.menu.insert"), inserting(editor))
        .menu(
            tr!("video-editor.menu.playback"),
            [
                entry(Command::PlayPause),
                entry(Command::Stop),
                entry(Command::Shuttle(Direction::Backward)),
                entry(Command::Pause),
                entry(Command::Shuttle(Direction::Forward)),
                menu_separator(),
                entry(Command::Step(-1)),
                entry(Command::Step(1)),
                entry(Command::PreviousEdit),
                entry(Command::NextEdit),
                entry(Command::PreviousKey),
                entry(Command::NextKey),
                entry(Command::GoToStart),
                entry(Command::GoToEnd),
                menu_separator(),
                entry(Command::MarkIn),
                entry(Command::MarkOut),
                entry(Command::GoToIn),
                entry(Command::GoToOut),
                entry(Command::ClearMarks),
            ],
        )
        .menu(
            tr!("video-editor.menu.markers"),
            [
                entry(Command::AddMarker),
                entry(Command::AddClipMarker),
                menu_separator(),
                entry(Command::PreviousMarker),
                entry(Command::NextMarker),
                menu_separator(),
                entry(Command::EditMarker),
                entry(Command::DeleteMarker),
                entry(Command::ClearMarkers),
            ],
        )
        .menu(tr!("video-editor.menu.view"), viewing(editor))
}

fn trimming(editor: &VideoEditor) -> MenuItem {
    let mut items: Vec<MenuItem> = Trimmer::ALL
        .map(|trimmer| {
            Command::Trimmer(trimmer)
                .entry(editor)
                .selected(editor.trimmer() == trimmer)
        })
        .into();
    items.extend([
        menu_separator(),
        Command::RippleTrimTo(EditDirection::Previous).entry(editor),
        Command::RippleTrimTo(EditDirection::Next).entry(editor),
        Command::TrimTo(EditDirection::Previous).entry(editor),
        Command::TrimTo(EditDirection::Next).entry(editor),
        Command::ExtendEdit.entry(editor),
    ]);
    menu_item(tr!("video-editor.menu.trim")).items(items)
}

fn inserting(editor: &VideoEditor) -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = Tool::made()
        .map(|tool| Command::Add(tool).entry(editor))
        .collect();
    items.push(menu_separator());
    items.push(Command::AddRange.entry(editor));
    items.push(Command::AddWhole.entry(editor));
    items.push(Command::AddCamera.entry(editor));
    items.push(menu_separator());
    items.push(effect_menu(editor));
    items.push(transition_menu(editor));
    items
}

pub(crate) fn transition_menu(editor: &VideoEditor) -> MenuItem {
    let mut families: Vec<MenuItem> = TransitionFamily::ALL
        .into_iter()
        .map(|family| {
            menu_item(wording::transition_family(family)).items(family.kinds().map(|kind| {
                menu_item(wording::transition_kind(kind))
                    .on_press(move |editor: &mut VideoEditor| editor.transit(kind))
            }))
        })
        .collect();
    if editor.has_removable_transition() {
        families.extend([
            menu_separator(),
            menu_item(tr!("video-editor.transition.remove"))
                .on_press(VideoEditor::remove_transition),
        ]);
    }
    menu_item(tr!("video-editor.transition.apply"))
        .enabled(!editor.transition_targets().is_empty())
        .items(families)
}

pub(crate) fn effect_menu(editor: &VideoEditor) -> MenuItem {
    menu_item(tr!("video-editor.menu.effects"))
        .enabled(editor.selected_visual().is_some())
        .items(Family::ALL.map(|family| {
            menu_item(family.name()).items(
                family
                    .kinds()
                    .map(|kind| Command::AddEffect(kind).entry(editor)),
            )
        }))
}

fn viewing(editor: &VideoEditor) -> Vec<MenuItem> {
    let mut items = vec![
        Command::ZoomIn.entry(editor),
        Command::ZoomOut.entry(editor),
        Command::ZoomToFit.entry(editor),
        menu_separator(),
        Command::KeyLanes
            .entry(editor)
            .selected(editor.keyframing().is_open()),
        Command::GraphEditor
            .entry(editor)
            .selected(editor.keyframing().is_graph()),
        menu_separator(),
        menu_header(tr!("video-editor.menu.quality")),
    ];
    items.extend(Quality::ALL.map(|quality| {
        Command::Quality(quality)
            .entry(editor)
            .selected(editor.quality() == quality)
    }));
    let display = editor.display();
    let height = editor.project().layer_height();
    items.extend([
        menu_separator(),
        menu_item(tr!("video-editor.menu.thumbnails")).items(Mode::ALL.map(|mode| {
            Command::Thumbnails(mode)
                .entry(editor)
                .selected(display.thumbnails == mode)
        })),
        menu_item(tr!("video-editor.menu.waveform")).items(Scale::ALL.map(|scale| {
            Command::Waveform(scale)
                .entry(editor)
                .selected(display.waveform == scale)
        })),
        menu_item(tr!("video-editor.menu.layer_height")).items(Height::PRESETS.map(|preset| {
            Command::LayerHeight(preset)
                .entry(editor)
                .selected(height == preset)
        })),
    ]);
    items
}
