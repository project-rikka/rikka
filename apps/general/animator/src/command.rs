use animator_inspector::ClothEditing;
use animator_library_browser::Shelving;
use animator_mmd_layout::{Shortcut, Viewpoint};
use std::sync::LazyLock;

use rikka_app::prelude::*;
use rikka_input::{ActionMap, Chord};
use rikka_ui::Command as Standard;

use animator_cast::BoneTool;
use animator_preferences::Layout;

use crate::animator::{Animator, Column, LookPart, Starter};
use crate::mmd::MmdAction;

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
    AddCamera,
    AddBoard,
    AddMirror,
    Cancel,
    LookThrough,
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
    ChooseReference,
    ShowReference,
    StartReferenceHere,
    ClearReference,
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
    RefineMotion,
    NodeDock,
    SoundDock,
    SplitDock,
    AddTrack,
    AddBackdropSound,
    SplitClips,
    Snapping,
    ResetLook(LookPart, Starter),
    SwitchLayout,
    Mmd(MmdAction),
}

const SHIFT_CONTROL: Modifiers = Modifiers {
    shift: true,
    control: true,
    ..Modifiers::NONE
};

const BINDINGS: [(Modifiers, Key, Command); 45] = [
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
    (SHIFT_CONTROL, Key::Char('r'), Command::ShowReference),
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
    (SHIFT_CONTROL, Key::Char('l'), Command::SwitchLayout),
    (Modifiers::NONE, Key::Escape, Command::Cancel),
];

const MMD_BINDINGS: [(Modifiers, Key, Command); 46] = [
    (Modifiers::CONTROL, Key::Char('n'), Command::NewScene),
    (Modifiers::CONTROL, Key::Char('o'), Command::OpenScene),
    (Modifiers::CONTROL, Key::Char('s'), Command::SaveScene),
    (SHIFT_CONTROL, Key::Char('s'), Command::SaveSceneAs),
    (Modifiers::NONE, Key::Enter, Command::Register),
    (Modifiers::CONTROL, Key::Char('z'), Command::Undo),
    (Modifiers::CONTROL, Key::Char('x'), Command::Redo),
    (Modifiers::CONTROL, Key::Char('c'), Command::Copy),
    (Modifiers::CONTROL, Key::Char('v'), Command::Paste),
    (Modifiers::NONE, Key::Delete, Command::DeleteKeys),
    (Modifiers::NONE, Key::ArrowLeft, Command::StepBack),
    (Modifiers::NONE, Key::ArrowRight, Command::StepForward),
    (Modifiers::CONTROL, Key::ArrowLeft, Command::PreviousKey),
    (Modifiers::CONTROL, Key::ArrowRight, Command::NextKey),
    (
        Modifiers::NONE,
        Key::ArrowUp,
        Command::Mmd(MmdAction::NextBone(false)),
    ),
    (
        Modifiers::NONE,
        Key::ArrowDown,
        Command::Mmd(MmdAction::NextBone(true)),
    ),
    (Modifiers::NONE, Key::Home, Command::GoToStart),
    (Modifiers::NONE, Key::End, Command::GoToEnd),
    (Modifiers::NONE, Key::Char('p'), Command::PlayPause),
    (
        Modifiers::NONE,
        Key::Char('c'),
        Command::Mmd(MmdAction::Tool(BoneTool::Select)),
    ),
    (
        Modifiers::NONE,
        Key::Char('x'),
        Command::Mmd(MmdAction::Tool(BoneTool::Rotate)),
    ),
    (
        Modifiers::NONE,
        Key::Char('z'),
        Command::Mmd(MmdAction::Tool(BoneTool::Move)),
    ),
    (
        Modifiers::NONE,
        Key::Char('a'),
        Command::Mmd(MmdAction::AllBones),
    ),
    (
        Modifiers::NONE,
        Key::Char('s'),
        Command::Mmd(MmdAction::UnregisteredBones),
    ),
    (
        Modifiers::NONE,
        Key::Char('i'),
        Command::Mmd(MmdAction::OpenColumn(Column::Bones)),
    ),
    (
        Modifiers::NONE,
        Key::Char('k'),
        Command::Mmd(MmdAction::CloseColumn(Column::Bones)),
    ),
    (
        Modifiers::NONE,
        Key::Char('u'),
        Command::Mmd(MmdAction::OpenColumn(Column::Morphs)),
    ),
    (
        Modifiers::NONE,
        Key::Char('j'),
        Command::Mmd(MmdAction::CloseColumn(Column::Morphs)),
    ),
    (
        Modifiers::NONE,
        Key::Char('f'),
        Command::Mmd(MmdAction::PasteElsewhere),
    ),
    (
        Modifiers::NONE,
        Key::Char('r'),
        Command::Mmd(MmdAction::Correct),
    ),
    (
        Modifiers::NONE,
        Key::Char('h'),
        Command::Mmd(MmdAction::RegisterMorphs),
    ),
    (
        Modifiers::NONE,
        Key::Char(']'),
        Command::Mmd(MmdAction::AutoCurve),
    ),
    (
        Modifiers::NONE,
        Key::Char('2'),
        Command::Mmd(MmdAction::View(Viewpoint::Front)),
    ),
    (
        Modifiers::NONE,
        Key::Char('8'),
        Command::Mmd(MmdAction::View(Viewpoint::Back)),
    ),
    (
        Modifiers::NONE,
        Key::Char('4'),
        Command::Mmd(MmdAction::View(Viewpoint::Left)),
    ),
    (
        Modifiers::NONE,
        Key::Char('6'),
        Command::Mmd(MmdAction::View(Viewpoint::Right)),
    ),
    (
        Modifiers::NONE,
        Key::Char('5'),
        Command::Mmd(MmdAction::View(Viewpoint::Top)),
    ),
    (
        Modifiers::NONE,
        Key::Char('0'),
        Command::Mmd(MmdAction::View(Viewpoint::Bottom)),
    ),
    (SHIFT_CONTROL, Key::Char('m'), Command::ExportMotion),
    (SHIFT_CONTROL, Key::Char('e'), Command::ExportVideo),
    (SHIFT_CONTROL, Key::Char('a'), Command::Add),
    (Modifiers::CONTROL, Key::Char('i'), Command::Inspector),
    (Modifiers::CONTROL, Key::Char('l'), Command::Library),
    (Modifiers::CONTROL, Key::Char('e'), Command::SwitchMode),
    (SHIFT_CONTROL, Key::Char('l'), Command::SwitchLayout),
    (Modifiers::NONE, Key::Escape, Command::Cancel),
];

fn keymap(bindings: &[(Modifiers, Key, Command)]) -> ActionMap<Command> {
    bindings
        .iter()
        .fold(ActionMap::new(), |map, (modifiers, key, command)| {
            map.bind(Chord::new(*modifiers, *key), *command)
        })
}

static KEYMAP: LazyLock<ActionMap<Command>> = LazyLock::new(|| keymap(&BINDINGS));

static MMD_KEYMAP: LazyLock<ActionMap<Command>> = LazyLock::new(|| keymap(&MMD_BINDINGS));

fn map_of(layout: Layout) -> &'static ActionMap<Command> {
    match layout {
        Layout::Studio => &KEYMAP,
        Layout::Mmd => &MMD_KEYMAP,
    }
}

impl Command {
    pub(crate) fn resolver(layout: Layout) -> impl Fn(Modifiers, Key) -> Option<Self> {
        let map = map_of(layout);
        move |modifiers, key| map.resolve(modifiers, key).copied()
    }

    pub(crate) fn mmd_chord(shortcut: Shortcut) -> Option<Chord> {
        let command = match shortcut {
            Shortcut::Tool(tool) => Self::Mmd(MmdAction::Tool(tool)),
            Shortcut::AllBones => Self::Mmd(MmdAction::AllBones),
            Shortcut::UnregisteredBones => Self::Mmd(MmdAction::UnregisteredBones),
            Shortcut::Register => Self::Register,
            Shortcut::PlayPause => Self::PlayPause,
        };
        command.chord(Layout::Mmd)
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

    fn chord(self, layout: Layout) -> Option<Chord> {
        map_of(layout).chord_for(&self)
    }

    pub(crate) fn tool(
        self,
        symbol: MaterialSymbol,
        label: Label,
        animator: &Animator,
    ) -> ToolButton {
        tool_button(symbol, label)
            .shortcut(self.chord(animator.layout()))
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
            Self::AddCamera => animator.add_camera(),
            Self::AddBoard => animator.add_board(),
            Self::AddMirror => animator.add_mirror(),
            Self::Cancel => animator.cancel(),
            Self::LookThrough => animator.toggle_look_through(),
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
            Self::ChooseReference => animator.choose_reference(),
            Self::ShowReference => animator.toggle_reference(),
            Self::StartReferenceHere => animator.start_reference_here(),
            Self::ClearReference => animator.clear_reference(),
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
            Self::RefineMotion => animator.toggle_refining(),
            Self::NodeDock => animator.toggle_node_dock(),
            Self::SoundDock => animator.toggle_sound_dock(),
            Self::SplitDock => animator.split_dock(),
            Self::AddTrack => animator.add_track(),
            Self::AddBackdropSound => animator.add_backdrop_sound(),
            Self::SplitClips => animator.split_sound(),
            Self::Snapping => animator.toggle_snapping(),
            Self::ResetLook(part, starter) => animator.reset_look(part, starter),
            Self::SwitchLayout => animator.toggle_layout(),
            Self::Mmd(action) => action.run(animator),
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
            Self::LookThrough => animator.can_look_through(),
            Self::Cancel => animator.can_cancel(),
            Self::ShowReference | Self::StartReferenceHere | Self::ClearReference => {
                animator.reference().video().is_some()
            }
            Self::Undo => animator.can_undo(),
            Self::Redo => animator.can_redo(),
            Self::Cut | Self::Copy => animator.can_copy(),
            Self::Duplicate => animator.can_duplicate(),
            Self::DeleteKeys => animator.can_delete(),
            Self::SplitClips => animator.can_split_sound(),
            Self::AddBackdropSound => animator.can_add_backdrop_sound(),
            Self::Snapping => animator.dock().shows_sound(),
            Self::Paste => animator.can_paste(),
            Self::Register => animator.can_register(),
            Self::ResetPose => animator.can_reset_pose(),
            Self::Pin => animator.can_pin(),
            Self::ReleaseHold => animator.can_release_hold(),
            Self::RefineMotion => animator.can_refine(),
            Self::DuplicateLiquid => animator.can_duplicate_liquid(),
            Self::RecomputeLiquids => animator.can_recompute_liquids(),
            Self::Add
            | Self::AddStage
            | Self::AddAccessory
            | Self::AddCamera
            | Self::AddBoard
            | Self::AddMirror
            | Self::AddLiquid
            | Self::Close
            | Self::ConnectAssistants
            | Self::Repeat
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::ZoomToFit
            | Self::RestView
            | Self::OutputSize
            | Self::ChooseReference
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
            | Self::SwitchLayout
            | Self::ResetLook(..) => true,
            Self::Mmd(action) => action.enabled(animator),
        }
    }

    pub(crate) fn entry(self, label: Label, animator: &Animator) -> MenuItem {
        let item = menu_item(label)
            .enabled(self.enabled(animator))
            .on_press(move |animator: &mut Animator| self.run(animator));
        match self.chord(animator.layout()) {
            Some(chord) => item.shortcut(chord.to_string()),
            None => item,
        }
    }
}
