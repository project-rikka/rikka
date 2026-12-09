use animator_inspector::ClothEditing;
use animator_library_browser::Shelving;
use std::sync::LazyLock;

use rikka_app::prelude::*;
use rikka_input::{ActionMap, Chord};
use rikka_ui::Command as Standard;

use crate::animator::{Animator, LookPart, Starter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    NewScene,
    OpenScene,
    SaveScene,
    SaveSceneAs,
    CollectScene,
    ExportMotion,
    ConnectAssistants,
    Add,
    AddStage,
    AddAccessory,
    AddLiquid,
    DuplicateLiquid,
    Close,
    PlayPause,
    Repeat,
    StepBack,
    StepForward,
    LeapBack,
    LeapForward,
    PreviousKey,
    NextKey,
    GoToStart,
    GoToEnd,
    ZoomIn,
    ZoomOut,
    ZoomToFit,
    FrameEveryone,
    RestView,
    OutputSize,
    ExportVideo,
    Physics(bool),
    ResetPhysics,
    Liquids(bool),
    RecomputeLiquids,
    SaveCloth,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    DeleteKeys,
    Register,
    ResetPose,
    Inspector,
    Library,
    SwitchMode,
    Pin,
    ReleaseHold,
    NodeDock,
    SoundDock,
    SplitDock,
    AddTrack,
    SplitClips,
    Snapping,
    ResetLook(LookPart, Starter),
}

const SHIFT_CONTROL: Modifiers = Modifiers {
    shift: true,
    control: true,
    ..Modifiers::NONE
};

const BINDINGS: [(Modifiers, Key, Command); 42] = [
    (Modifiers::CONTROL, Key::Char('n'), Command::NewScene),
    (Modifiers::CONTROL, Key::Char('o'), Command::OpenScene),
    (Modifiers::CONTROL, Key::Char('s'), Command::SaveScene),
    (SHIFT_CONTROL, Key::Char('s'), Command::SaveSceneAs),
    (SHIFT_CONTROL, Key::Char('m'), Command::ExportMotion),
    (SHIFT_CONTROL, Key::Char('a'), Command::Add),
    (Modifiers::NONE, Key::Space, Command::PlayPause),
    (Modifiers::NONE, Key::ArrowLeft, Command::StepBack),
    (Modifiers::NONE, Key::ArrowRight, Command::StepForward),
    (Modifiers::SHIFT, Key::ArrowLeft, Command::LeapBack),
    (Modifiers::SHIFT, Key::ArrowRight, Command::LeapForward),
    (Modifiers::NONE, Key::ArrowUp, Command::PreviousKey),
    (Modifiers::NONE, Key::ArrowDown, Command::NextKey),
    (Modifiers::NONE, Key::Home, Command::GoToStart),
    (Modifiers::NONE, Key::End, Command::GoToEnd),
    (Modifiers::NONE, Key::Char('='), Command::ZoomIn),
    (Modifiers::SHIFT, Key::Char('='), Command::ZoomIn),
    (Modifiers::NONE, Key::Char('+'), Command::ZoomIn),
    (Modifiers::SHIFT, Key::Char('+'), Command::ZoomIn),
    (Modifiers::NONE, Key::Char('-'), Command::ZoomOut),
    (Modifiers::NONE, Key::Char('\\'), Command::ZoomToFit),
    (Modifiers::NONE, Key::Char('f'), Command::FrameEveryone),
    (SHIFT_CONTROL, Key::Char('e'), Command::ExportVideo),
    (Modifiers::CONTROL, Key::Char('z'), Command::Undo),
    (Modifiers::CONTROL, Key::Char('y'), Command::Redo),
    (SHIFT_CONTROL, Key::Char('z'), Command::Redo),
    (Modifiers::CONTROL, Key::Char('x'), Command::Cut),
    (Modifiers::CONTROL, Key::Char('c'), Command::Copy),
    (Modifiers::CONTROL, Key::Char('v'), Command::Paste),
    (Modifiers::CONTROL, Key::Char('d'), Command::Duplicate),
    (Modifiers::NONE, Key::Delete, Command::DeleteKeys),
    (Modifiers::NONE, Key::Backspace, Command::DeleteKeys),
    (Modifiers::CONTROL, Key::Char('b'), Command::SplitClips),
    (Modifiers::NONE, Key::Char('s'), Command::Snapping),
    (Modifiers::NONE, Key::Enter, Command::Register),
    (Modifiers::CONTROL, Key::Char('i'), Command::Inspector),
    (Modifiers::CONTROL, Key::Char('l'), Command::Library),
    (Modifiers::CONTROL, Key::Char('e'), Command::SwitchMode),
    (Modifiers::NONE, Key::Char('p'), Command::Pin),
    (Modifiers::NONE, Key::Char('g'), Command::ReleaseHold),
    (SHIFT_CONTROL, Key::Char('g'), Command::NodeDock),
    (SHIFT_CONTROL, Key::Char('u'), Command::SoundDock),
];

static KEYMAP: LazyLock<ActionMap<Command>> = LazyLock::new(|| {
    BINDINGS
        .into_iter()
        .fold(ActionMap::new(), |map, (modifiers, key, command)| {
            map.bind(Chord::new(modifiers, key), command)
        })
});

impl Command {
    pub(crate) fn pressed(modifiers: Modifiers, key: Key) -> Option<Self> {
        KEYMAP.resolve(modifiers, key).copied()
    }

    pub(crate) fn from_standard(standard: Standard) -> Option<Command> {
        Some(match standard {
            Standard::Undo => Command::Undo,
            Standard::Redo => Command::Redo,
            Standard::Cut => Command::Cut,
            Standard::Copy => Command::Copy,
            Standard::Paste => Command::Paste,
            _ => return None,
        })
    }

    fn chord(self) -> Option<Chord> {
        KEYMAP.chord_for(&self)
    }

    pub(crate) fn tool(
        self,
        symbol: MaterialSymbol,
        label: Label,
        animator: &Animator,
    ) -> ToolButton {
        tool_button(symbol, label)
            .shortcut(self.chord())
            .enabled(self.enabled(animator))
            .on_press(move |animator: &mut Animator| self.run(animator))
    }

    pub(crate) fn run(self, animator: &mut Animator) {
        match self {
            Self::NewScene => animator.ask_for_new_scene(),
            Self::OpenScene => animator.ask_to_open_scene(),
            Self::SaveScene => animator.save_scene(),
            Self::SaveSceneAs => animator.save_scene_as(),
            Self::CollectScene => animator.collect_scene(),
            Self::ExportMotion => animator.open_motion_export(),
            Self::ConnectAssistants => {
                rikka_assist_connect::open(animator_assistant::KIT.name(), tr!("animator.title"))
            }
            Self::Add => animator.add(),
            Self::AddStage => animator.choose_stage(),
            Self::AddAccessory => animator.choose_accessories(),
            Self::AddLiquid => animator.add_liquid(),
            Self::DuplicateLiquid => animator.duplicate_liquid(),
            Self::Close => animator.ask_to_close(),
            Self::PlayPause => animator.play_pause(),
            Self::Repeat => animator.toggle_repeat(),
            Self::StepBack => animator.step(-1),
            Self::StepForward => animator.step(1),
            Self::LeapBack => animator.step(-10),
            Self::LeapForward => animator.step(10),
            Self::PreviousKey => animator.go_to_key(false),
            Self::NextKey => animator.go_to_key(true),
            Self::GoToStart => animator.go_to(0),
            Self::GoToEnd => animator.go_to_end(),
            Self::ZoomIn => animator.zoom(true),
            Self::ZoomOut => animator.zoom(false),
            Self::ZoomToFit => animator.zoom_to_fit(),
            Self::FrameEveryone => animator.frame_all(),
            Self::RestView => animator.rest_view(),
            Self::OutputSize => animator.output_mut().start_sizing(),
            Self::ExportVideo => animator.open_export(),
            Self::Physics(on) => animator.set_physics(on),
            Self::ResetPhysics => animator.reset_physics(),
            Self::Liquids(on) => animator.set_pouring(on),
            Self::RecomputeLiquids => animator.recompute_liquids(),
            Self::SaveCloth => animator.save_cloth(),
            Self::Undo => animator.undo(),
            Self::Redo => animator.redo(),
            Self::Cut => animator.cut(),
            Self::Copy => animator.copy(),
            Self::Paste => animator.paste(),
            Self::Duplicate => animator.duplicate_sound_picks(),
            Self::DeleteKeys => animator.delete(),
            Self::Register => animator.register(),
            Self::ResetPose => animator.reset_pose(),
            Self::Inspector => animator.toggle_inspector(),
            Self::Library => animator.toggle_library(),
            Self::SwitchMode => animator.switch_mode(),
            Self::Pin => animator.pin_chosen(),
            Self::ReleaseHold => animator.release_holds(),
            Self::NodeDock => animator.toggle_node_dock(),
            Self::SoundDock => animator.toggle_sound_dock(),
            Self::SplitDock => animator.split_dock(),
            Self::AddTrack => animator.add_track(),
            Self::SplitClips => animator.split_sound(),
            Self::Snapping => animator.toggle_snapping(),
            Self::ResetLook(part, starter) => animator.reset_look(part, starter),
        }
    }

    pub(crate) fn enabled(self, animator: &Animator) -> bool {
        match self {
            Self::FrameEveryone => {
                !animator.cast().figures().is_empty() || animator.cast().props().next().is_some()
            }
            Self::ResetPhysics => {
                animator.is_physics_enabled() && !animator.cast().figures().is_empty()
            }
            Self::PlayPause | Self::PreviousKey | Self::NextKey | Self::GoToEnd => {
                animator.transport().length() > 0.0
            }
            Self::NewScene
            | Self::OpenScene
            | Self::SaveScene
            | Self::SaveSceneAs
            | Self::CollectScene => animator.can_file(),
            Self::ExportMotion => animator.can_export_motion(),
            Self::SaveCloth => animator.can_save_cloth(),
            Self::ExportVideo => animator.can_export(),
            Self::Undo => animator.can_undo(),
            Self::Redo => animator.can_redo(),
            Self::Cut | Self::Copy => animator.can_copy(),
            Self::Duplicate => animator.can_duplicate(),
            Self::DeleteKeys => animator.can_delete(),
            Self::SplitClips => animator.can_split_sound(),
            Self::Snapping => animator.dock().shows_sound(),
            Self::Paste => animator.can_paste(),
            Self::Register => animator.can_register(),
            Self::ResetPose => animator.can_reset_pose(),
            Self::Pin => animator.can_pin(),
            Self::ReleaseHold => animator.can_release_hold(),
            Self::DuplicateLiquid => animator.can_duplicate_liquid(),
            Self::RecomputeLiquids => animator.can_recompute_liquids(),
            Self::Add
            | Self::AddStage
            | Self::AddAccessory
            | Self::AddLiquid
            | Self::Close
            | Self::ConnectAssistants
            | Self::Repeat
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::ZoomToFit
            | Self::RestView
            | Self::OutputSize
            | Self::Physics(_)
            | Self::Liquids(_)
            | Self::StepBack
            | Self::StepForward
            | Self::LeapBack
            | Self::LeapForward
            | Self::GoToStart
            | Self::Inspector
            | Self::Library
            | Self::SwitchMode
            | Self::NodeDock
            | Self::SoundDock
            | Self::SplitDock
            | Self::AddTrack
            | Self::ResetLook(..) => true,
        }
    }

    pub(crate) fn entry(self, label: Label, animator: &Animator) -> MenuItem {
        let item = menu_item(label)
            .enabled(self.enabled(animator))
            .on_press(move |animator: &mut Animator| self.run(animator));
        match self.chord() {
            Some(chord) => item.shortcut(chord.to_string()),
            None => item,
        }
    }
}
