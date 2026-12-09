use std::sync::LazyLock;

use rikka_app::prelude::*;
use rikka_effects::Kind;
use rikka_input::{ActionMap, Chord};
use rikka_ui::Command as Standard;
use video_editor_project::Point;

use crate::editor::{EditDirection, VideoEditor};
use crate::quality::Quality;
use crate::tool::Tool;
use crate::transport::Direction;
use crate::trimmer::Trimmer;
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    New,
    Open,
    Import,
    Save,
    SaveAs,
    Export,
    ExportFrame,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    PasteAttributes,
    PasteEffects,
    RemoveEffects,
    RelinkMedia,
    ReplaceMedia,
    SelectAll,
    Deselect,
    Delete,
    RippleDelete,
    Split,
    Snapping,
    PlayPause,
    Stop,
    Pause,
    Shuttle(Direction),
    Step(i64),
    PreviousEdit,
    NextEdit,
    GoToStart,
    GoToEnd,
    MarkIn,
    MarkOut,
    ClearMarks,
    GoToIn,
    GoToOut,
    ZoomIn,
    ZoomOut,
    ZoomToFit,
    Arm(Tool),
    Add(Tool),
    AddRange,
    AddWhole,
    AddCamera,
    AddEffect(Kind),
    PreviousKey,
    NextKey,
    KeyLanes,
    GraphEditor,
    Interpolate(video_editor_project::Interpolation),
    Quality(Quality),
    Thumbnails(video_editor_filmstrip::Mode),
    Waveform(rikka_waveform::Scale),
    LayerHeight(video_editor_project::Height),
    Trimmer(Trimmer),
    RippleTrimTo(EditDirection),
    TrimTo(EditDirection),
    ExtendEdit,
    AddMarker,
    AddClipMarker,
    PreviousMarker,
    NextMarker,
    EditMarker,
    DeleteMarker,
    ClearMarkers,
    ProjectSettings,
}

const CONTROL_SHIFT: Modifiers = Modifiers {
    shift: true,
    control: true,
    ..Modifiers::NONE
};

const CONTROL_ALT: Modifiers = Modifiers {
    alt: true,
    control: true,
    ..Modifiers::NONE
};

const BINDINGS: [(Modifiers, Key, Command); 69] = [
    (Modifiers::CONTROL, Key::Char('n'), Command::New),
    (Modifiers::CONTROL, Key::Char('o'), Command::Open),
    (Modifiers::CONTROL, Key::Char('i'), Command::Import),
    (Modifiers::CONTROL, Key::Char('s'), Command::Save),
    (CONTROL_SHIFT, Key::Char('s'), Command::SaveAs),
    (Modifiers::CONTROL, Key::Char('m'), Command::Export),
    (CONTROL_SHIFT, Key::Char('e'), Command::ExportFrame),
    (Modifiers::CONTROL, Key::Char('q'), Command::Quit),
    (Modifiers::CONTROL, Key::Char('z'), Command::Undo),
    (Modifiers::CONTROL, Key::Char('y'), Command::Redo),
    (CONTROL_SHIFT, Key::Char('z'), Command::Redo),
    (Modifiers::CONTROL, Key::Char('x'), Command::Cut),
    (Modifiers::CONTROL, Key::Char('c'), Command::Copy),
    (Modifiers::CONTROL, Key::Char('v'), Command::Paste),
    (CONTROL_ALT, Key::Char('v'), Command::PasteAttributes),
    (Modifiers::CONTROL, Key::Char('a'), Command::SelectAll),
    (Modifiers::NONE, Key::Escape, Command::Deselect),
    (CONTROL_SHIFT, Key::Char('a'), Command::Deselect),
    (Modifiers::NONE, Key::Delete, Command::Delete),
    (Modifiers::NONE, Key::Backspace, Command::Delete),
    (Modifiers::SHIFT, Key::Delete, Command::RippleDelete),
    (Modifiers::SHIFT, Key::Backspace, Command::RippleDelete),
    (Modifiers::CONTROL, Key::Char('b'), Command::Split),
    (Modifiers::NONE, Key::Char('s'), Command::Snapping),
    (Modifiers::NONE, Key::Space, Command::PlayPause),
    (
        Modifiers::NONE,
        Key::Char('l'),
        Command::Shuttle(Direction::Forward),
    ),
    (
        Modifiers::NONE,
        Key::Char('j'),
        Command::Shuttle(Direction::Backward),
    ),
    (Modifiers::NONE, Key::Char('k'), Command::Pause),
    (Modifiers::NONE, Key::ArrowLeft, Command::Step(-1)),
    (Modifiers::NONE, Key::ArrowRight, Command::Step(1)),
    (Modifiers::SHIFT, Key::ArrowLeft, Command::Step(-5)),
    (Modifiers::SHIFT, Key::ArrowRight, Command::Step(5)),
    (Modifiers::CONTROL, Key::ArrowLeft, Command::PreviousEdit),
    (Modifiers::CONTROL, Key::ArrowRight, Command::NextEdit),
    (Modifiers::NONE, Key::Home, Command::GoToStart),
    (Modifiers::NONE, Key::End, Command::GoToEnd),
    (Modifiers::NONE, Key::Char('i'), Command::MarkIn),
    (Modifiers::NONE, Key::Char('o'), Command::MarkOut),
    (CONTROL_SHIFT, Key::Char('x'), Command::ClearMarks),
    (Modifiers::SHIFT, Key::Char('i'), Command::GoToIn),
    (Modifiers::SHIFT, Key::Char('o'), Command::GoToOut),
    (Modifiers::NONE, Key::Char('='), Command::ZoomIn),
    (Modifiers::NONE, Key::Char('+'), Command::ZoomIn),
    (Modifiers::SHIFT, Key::Char('+'), Command::ZoomIn),
    (Modifiers::NONE, Key::Char('-'), Command::ZoomOut),
    (Modifiers::NONE, Key::Char('\\'), Command::ZoomToFit),
    (Modifiers::NONE, Key::Char('.'), Command::Stop),
    (Modifiers::NONE, Key::Char('v'), Command::Arm(Tool::Select)),
    (Modifiers::NONE, Key::Char('y'), Command::Arm(Tool::Anchor)),
    (Modifiers::NONE, Key::Char('t'), Command::Arm(Tool::Text)),
    (
        Modifiers::NONE,
        Key::Char('b'),
        Command::Trimmer(Trimmer::Ripple),
    ),
    (
        Modifiers::NONE,
        Key::Char('n'),
        Command::Trimmer(Trimmer::Roll),
    ),
    (
        Modifiers::SHIFT,
        Key::Char('y'),
        Command::Trimmer(Trimmer::Slip),
    ),
    (
        Modifiers::SHIFT,
        Key::Char('u'),
        Command::Trimmer(Trimmer::Slide),
    ),
    (
        Modifiers::NONE,
        Key::Char('q'),
        Command::RippleTrimTo(EditDirection::Previous),
    ),
    (
        Modifiers::NONE,
        Key::Char('w'),
        Command::RippleTrimTo(EditDirection::Next),
    ),
    (
        Modifiers::ALT,
        Key::Char('q'),
        Command::TrimTo(EditDirection::Previous),
    ),
    (
        Modifiers::ALT,
        Key::Char('w'),
        Command::TrimTo(EditDirection::Next),
    ),
    (Modifiers::NONE, Key::Char('e'), Command::ExtendEdit),
    (Modifiers::NONE, Key::Char('m'), Command::AddMarker),
    (Modifiers::ALT, Key::Char('m'), Command::AddClipMarker),
    (Modifiers::SHIFT, Key::Char('m'), Command::NextMarker),
    (CONTROL_SHIFT, Key::Char('m'), Command::PreviousMarker),
    (CONTROL_ALT, Key::Char('m'), Command::ClearMarkers),
    (Modifiers::NONE, Key::Char('u'), Command::KeyLanes),
    (Modifiers::SHIFT, Key::F(3), Command::GraphEditor),
    (
        Modifiers::NONE,
        Key::F(9),
        Command::Interpolate(video_editor_project::Interpolation::EasyEase),
    ),
    (
        Modifiers::SHIFT,
        Key::F(9),
        Command::Interpolate(video_editor_project::Interpolation::EasyEaseIn),
    ),
    (
        CONTROL_SHIFT,
        Key::F(9),
        Command::Interpolate(video_editor_project::Interpolation::EasyEaseOut),
    ),
];

static KEYMAP: LazyLock<ActionMap<Command>> = LazyLock::new(|| {
    BINDINGS
        .into_iter()
        .fold(ActionMap::new(), |map, (modifiers, key, command)| {
            map.bind(Chord::new(modifiers, key), command)
        })
});

impl Command {
    pub(crate) fn pressed(modifiers: Modifiers, key: Key) -> Option<Command> {
        KEYMAP.resolve(modifiers, key).copied()
    }

    pub(crate) fn from_standard(standard: Standard) -> Option<Command> {
        Some(match standard {
            Standard::Undo => Command::Undo,
            Standard::Redo => Command::Redo,
            Standard::Cut => Command::Cut,
            Standard::Copy => Command::Copy,
            Standard::Paste => Command::Paste,
            Standard::SelectAll => Command::SelectAll,
            Standard::SelectNone => Command::Deselect,
            _ => return None,
        })
    }

    pub(crate) fn chord(self) -> Option<Chord> {
        KEYMAP.chord_for(&self)
    }

    pub(crate) fn tooltip(self) -> Tooltip {
        Tooltip::new(wording::command(self)).shortcut(self.chord())
    }

    pub(crate) fn tool(self, symbol: MaterialSymbol, editor: &VideoEditor) -> ToolButton {
        tool_button(symbol, wording::command(self))
            .shortcut(self.chord())
            .enabled(self.enabled(editor))
            .on_press(move |editor: &mut VideoEditor| self.run(editor))
    }

    pub(crate) fn run(self, editor: &mut VideoEditor) {
        match self {
            Command::New => editor.ask_to_start_over(),
            Command::Open => editor.ask_to_open(),
            Command::Import => editor.select_footage(),
            Command::Save => editor.save(),
            Command::SaveAs => editor.save_as(),
            Command::Export => editor.open_export(None),
            Command::ExportFrame => editor.open_export(Some(video_editor_export::Target::Still)),
            Command::Quit => editor.ask_to_close(),
            Command::Undo => editor.undo(),
            Command::Redo => editor.redo(),
            Command::Cut if editor.has_picked_keys() => editor.cut_keys(),
            Command::Copy if editor.has_picked_keys() => editor.copy_keys(),
            Command::Paste if editor.can_paste_keys() => editor.paste_keys(),
            Command::Deselect if editor.has_picked_keys() => editor.pick_keys(Vec::new()),
            Command::Delete if editor.has_picked_keys() => editor.delete_keys(),
            Command::Cut => editor.cut_selected(),
            Command::Copy => editor.copy(),
            Command::Paste => editor.paste(),
            Command::PasteAttributes => editor.open_pasting(),
            Command::PasteEffects => editor.paste_effects(),
            Command::RemoveEffects => editor.remove_effects(),
            Command::RelinkMedia => editor.open_relink(),
            Command::ReplaceMedia => editor.replace_media(),
            Command::SelectAll => editor.select_all(),
            Command::Deselect => editor.escape(),
            Command::Delete => editor.delete(false),
            Command::RippleDelete => editor.delete(true),
            Command::Split => editor.split_at_playhead(),
            Command::Snapping => editor.toggle_snapping(),
            Command::PlayPause => editor.play_pause(),
            Command::Stop => editor.stop(),
            Command::Pause => editor.pause(),
            Command::Shuttle(direction) => editor.shuttle(direction),
            Command::Step(frames) => editor.step(frames),
            Command::PreviousEdit => editor.go_to_edit(false),
            Command::NextEdit => editor.go_to_edit(true),
            Command::GoToStart => editor.go_to(0),
            Command::GoToEnd => editor.go_to(editor.project().end()),
            Command::MarkIn => editor.mark(Point::In),
            Command::MarkOut => editor.mark(Point::Out),
            Command::ClearMarks => editor.clear_marks(),
            Command::GoToIn => editor.go_to_mark(Point::In),
            Command::GoToOut => editor.go_to_mark(Point::Out),
            Command::ZoomIn => editor.zoom(true),
            Command::ZoomOut => editor.zoom(false),
            Command::ZoomToFit => editor.zoom_to_fit(),
            Command::Arm(Tool::Select) => editor.select_everywhere(),
            Command::Arm(tool) => editor.set_tool(tool),
            Command::Trimmer(trimmer) => editor.set_trimmer(trimmer),
            Command::Add(tool) => editor.add(tool),
            Command::AddRange => editor.add_range(Some(editor.range_shape())),
            Command::AddWhole => editor.add_range(None),
            Command::AddCamera => editor.add_camera(),
            Command::AddEffect(kind) => editor.add_effect(kind),
            Command::PreviousKey => editor.go_to_key(false),
            Command::NextKey => editor.go_to_key(true),
            Command::KeyLanes => editor.toggle_key_lanes(),
            Command::GraphEditor => editor.toggle_graph(),
            Command::Interpolate(interpolation) => editor.interpolate_keys(interpolation),
            Command::Quality(quality) => editor.set_quality(quality),
            Command::Thumbnails(mode) => editor.show_thumbnails(mode),
            Command::Waveform(scale) => editor.show_waveforms(scale),
            Command::LayerHeight(height) => editor.resize_layers(height),
            Command::RippleTrimTo(direction) => editor.ripple_trim_to_playhead(direction),
            Command::TrimTo(direction) => editor.trim_to_playhead(direction),
            Command::ExtendEdit => editor.extend_to_playhead(),
            Command::AddMarker => editor.add_marker(),
            Command::AddClipMarker => editor.add_clip_marker(),
            Command::PreviousMarker => editor.go_to_marker(false),
            Command::NextMarker => editor.go_to_marker(true),
            Command::EditMarker => editor.edit_marker_here(),
            Command::DeleteMarker => editor.delete_marker_here(),
            Command::ClearMarkers => editor.clear_markers(),
            Command::ProjectSettings => editor.open_reformat(),
        }
    }

    pub(crate) fn enabled(self, editor: &VideoEditor) -> bool {
        if editor.is_modal() {
            return false;
        }
        let project = editor.project();
        let marks = project.marks();
        let selected = !editor.selected().is_empty();
        match self {
            Command::Undo => editor.document().undoable().is_some(),
            Command::Export | Command::ExportFrame => editor.can_export(),
            Command::Redo => editor.document().redoable().is_some(),
            Command::Delete => selected || editor.has_removable_transition(),
            Command::Cut | Command::Copy | Command::RippleDelete => selected,
            Command::Deselect => {
                selected
                    || editor.selected_edit_point().is_some()
                    || editor.tool() != Tool::Select
                    || editor.trimmer() != Trimmer::Select
                    || editor.marking().is_some()
            }
            Command::Paste => editor.can_paste() || editor.can_paste_keys(),
            Command::PasteAttributes => editor.can_paste_attributes(),
            Command::PasteEffects => editor.can_paste_effects(),
            Command::RemoveEffects => editor.can_remove_effects(),
            Command::RelinkMedia => editor.can_relink(),
            Command::ReplaceMedia => editor.can_replace_media(),
            Command::SelectAll | Command::Split | Command::ZoomToFit => !project.is_empty(),
            Command::PlayPause | Command::Shuttle(_) => !project.is_empty(),
            Command::ClearMarks => marks.mark_in.is_some() || marks.mark_out.is_some(),
            Command::GoToIn => marks.mark_in.is_some(),
            Command::GoToOut => marks.mark_out.is_some(),
            Command::AddEffect(_) => editor.selected_visual().is_some(),
            Command::PreviousKey | Command::NextKey => editor
                .selected_animated()
                .is_some_and(video_editor_project::Clip::is_animated),
            Command::KeyLanes | Command::GraphEditor => editor.selected_animated().is_some(),
            Command::Interpolate(_) => editor.has_picked_keys(),
            Command::RippleTrimTo(_) | Command::TrimTo(_) => !project.is_empty(),
            Command::ExtendEdit => selected || editor.selected_edit_point().is_some(),
            Command::AddClipMarker => editor.can_add_clip_marker(),
            Command::PreviousMarker | Command::NextMarker => !editor.marker_frames().is_empty(),
            Command::EditMarker | Command::DeleteMarker => editor.marker_here().is_some(),
            Command::ClearMarkers => !project.markers().is_empty(),
            _ => true,
        }
    }

    pub(crate) fn entry(self, editor: &VideoEditor) -> MenuItem {
        self.entry_named(wording::command(self), editor)
    }

    pub(crate) fn entry_named(self, label: Label, editor: &VideoEditor) -> MenuItem {
        let item = menu_item(label)
            .enabled(self.enabled(editor))
            .on_press(move |editor: &mut VideoEditor| self.run(editor));
        match self.chord() {
            Some(chord) => item.shortcut(chord.to_string()),
            None => item,
        }
    }
}
