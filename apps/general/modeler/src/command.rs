use std::sync::LazyLock;

use modeler_assistant::{HistoryOrder, Order, Start, Travel};
use modeler_session::{Along, Delete, Filling, Ground, Kind, Lay, Mark, Merge, Operation};
use modeler_view::Shade;
use rikka_app::prelude::*;
use rikka_input::{ActionMap, Chord};
use rikka_mesh_edit::{NonManifold, SelectAction, SelectMode, WalkDelimit};
use rikka_ui::Command as Standard;

use crate::modeler::Modeler;
use crate::orbit::Look;
use crate::tool::Tool;
use crate::uv::{Under, has_faces};
use crate::workspace::Workspace;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    New(Start),
    Open,
    Save,
    SaveAs,
    Export,
    ConnectAssistants,
    Close,
    Undo,
    Redo,
    GoTo(Workspace),
    EditMesh,
    Kinds(SelectMode),
    Islands,
    SelectAll,
    SelectNone,
    Invert,
    More,
    Less,
    Linked,
    LinkedHere,
    Loops,
    Rings,
    Rims,
    Broken,
    Pick(Tool),
    Begin(Kind),
    CutLoop,
    Run(Operation),
    Duplicate,
    Delete,
    Hide,
    Reveal,
    Through,
    Mirror,
    Reach,
    Frame,
    FrameAll,
    Look(Look),
    Flatten,
    LieOn(Under),
    Stretch,
    TurnLayout,
    FlipLayout(usize),
    PickColor,
    SwapColors,
    LargerBrush,
    SmallerBrush,
    FillEverything,
    AddDrawing,
    PlainColors,
}

const CONTROL_SHIFT: Modifiers = Modifiers {
    shift: true,
    control: true,
    ..Modifiers::NONE
};
const ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::NONE
};
const DISTANCE: f32 = 0.0001;
const MARGIN: f32 = 0.01;

pub(crate) const UNWRAP: Operation = Operation::Lay(Lay::Unwrap {
    finds_seams: false,
    margin: MARGIN,
});
pub(crate) const UNWRAP_ALONE: Operation = Operation::Lay(Lay::Unwrap {
    finds_seams: true,
    margin: MARGIN,
});
pub(crate) const PACK: Operation = Operation::Lay(Lay::Pack {
    margin: MARGIN,
    turns: true,
});
pub(crate) const RELAX: Operation = Operation::Lay(Lay::Relax { rounds: 20 });
pub(crate) const PIN: Operation = Operation::Lay(Lay::Pin(true));
pub(crate) const UNPIN: Operation = Operation::Lay(Lay::Pin(false));
pub(crate) const STITCH: Operation = Operation::Lay(Lay::Stitch);
pub(crate) const TEAR_OFF: Operation = Operation::Lay(Lay::TearOff);
pub(crate) const EVEN_OUT: Operation = Operation::Lay(Lay::EvenOut);
pub(crate) const STRAIGHTEN: Operation = Operation::Lay(Lay::Straighten);
pub(crate) const ALIGN_U: Operation = Operation::Lay(Lay::Align(Along::U));
pub(crate) const ALIGN_V: Operation = Operation::Lay(Lay::Align(Along::V));

pub(crate) const SMOOTHING: Operation = Operation::Smooth {
    times: 5,
    strength: 0.5,
    along_surface: false,
};
pub(crate) const BRIDGE: Operation = Operation::Bridge { segments: 1 };
pub(crate) const WELD: Operation = Operation::Merge(Merge::Distance(DISTANCE));

const BINDINGS: [(Modifiers, Key, Command); 52] = [
    (
        Modifiers::CONTROL,
        Key::Char('n'),
        Command::New(Start::None),
    ),
    (Modifiers::CONTROL, Key::Char('o'), Command::Open),
    (Modifiers::CONTROL, Key::Char('s'), Command::Save),
    (CONTROL_SHIFT, Key::Char('s'), Command::SaveAs),
    (CONTROL_SHIFT, Key::Char('e'), Command::Export),
    (Modifiers::CONTROL, Key::Char('q'), Command::Close),
    (Modifiers::CONTROL, Key::Char('z'), Command::Undo),
    (CONTROL_SHIFT, Key::Char('z'), Command::Redo),
    (Modifiers::CONTROL, Key::Char('y'), Command::Redo),
    (Modifiers::NONE, Key::Tab, Command::EditMesh),
    (
        Modifiers::NONE,
        Key::Char('1'),
        Command::Kinds(SelectMode::VERT),
    ),
    (
        Modifiers::NONE,
        Key::Char('2'),
        Command::Kinds(SelectMode::EDGE),
    ),
    (
        Modifiers::NONE,
        Key::Char('3'),
        Command::Kinds(SelectMode::FACE),
    ),
    (Modifiers::NONE, Key::Char('4'), Command::Islands),
    (Modifiers::NONE, Key::Char('l'), Command::LinkedHere),
    (Modifiers::NONE, Key::Char('u'), Command::Run(UNWRAP)),
    (Modifiers::SHIFT, Key::Char('u'), Command::Run(UNWRAP_ALONE)),
    (Modifiers::NONE, Key::Char('p'), Command::Run(PIN)),
    (ALT, Key::Char('p'), Command::Run(UNPIN)),
    (Modifiers::CONTROL, Key::Char('p'), Command::Run(PACK)),
    (ALT, Key::Char('v'), Command::Run(STITCH)),
    (Modifiers::NONE, Key::Char('v'), Command::Run(TEAR_OFF)),
    (Modifiers::NONE, Key::Char('a'), Command::SelectAll),
    (ALT, Key::Char('a'), Command::SelectNone),
    (Modifiers::CONTROL, Key::Char('i'), Command::Invert),
    (Modifiers::CONTROL, Key::Char('+'), Command::More),
    (Modifiers::CONTROL, Key::Char('-'), Command::Less),
    (Modifiers::CONTROL, Key::Char('l'), Command::Linked),
    (Modifiers::NONE, Key::Char('w'), Command::Pick(Tool::Select)),
    (Modifiers::NONE, Key::Char('g'), Command::Begin(Kind::Move)),
    (Modifiers::NONE, Key::Char('r'), Command::Begin(Kind::Turn)),
    (Modifiers::NONE, Key::Char('s'), Command::Begin(Kind::Scale)),
    (
        Modifiers::NONE,
        Key::Char('e'),
        Command::Begin(Kind::Extrude),
    ),
    (Modifiers::NONE, Key::Char('i'), Command::Begin(Kind::Inset)),
    (
        Modifiers::CONTROL,
        Key::Char('b'),
        Command::Begin(Kind::Bevel),
    ),
    (Modifiers::CONTROL, Key::Char('r'), Command::CutLoop),
    (Modifiers::SHIFT, Key::Char('d'), Command::Duplicate),
    (Modifiers::NONE, Key::Char('x'), Command::Delete),
    (Modifiers::NONE, Key::Delete, Command::Delete),
    (
        Modifiers::CONTROL,
        Key::Char('x'),
        Command::Run(Operation::Delete(Delete::Dissolve)),
    ),
    (
        Modifiers::NONE,
        Key::Char('m'),
        Command::Run(Operation::Merge(Merge::Middle)),
    ),
    (
        Modifiers::NONE,
        Key::Char('f'),
        Command::Run(Operation::Fill(Filling::Polygon)),
    ),
    (
        Modifiers::SHIFT,
        Key::Char('n'),
        Command::Run(Operation::FaceOutwards),
    ),
    (Modifiers::NONE, Key::Char('h'), Command::Hide),
    (ALT, Key::Char('h'), Command::Reveal),
    (ALT, Key::Char('z'), Command::Through),
    (Modifiers::NONE, Key::Char('o'), Command::Reach),
    (Modifiers::SHIFT, Key::Char('x'), Command::Mirror),
    (Modifiers::NONE, Key::Char('.'), Command::Frame),
    (Modifiers::NONE, Key::Home, Command::FrameAll),
    (CONTROL_SHIFT, Key::Char('+'), Command::More),
    (Modifiers::CONTROL, Key::Char('a'), Command::Run(EVEN_OUT)),
];

/// What keys mean while painting, before what they mean otherwise.
const PAINT_BINDINGS: [(Modifiers, Key, Command); 9] = [
    (Modifiers::NONE, Key::Char('b'), Command::Pick(Tool::Brush)),
    (Modifiers::NONE, Key::Char('e'), Command::Pick(Tool::Eraser)),
    (Modifiers::NONE, Key::Char('f'), Command::Pick(Tool::Fill)),
    (Modifiers::NONE, Key::Char('i'), Command::Pick(Tool::Picker)),
    (Modifiers::NONE, Key::Char('s'), Command::PickColor),
    (Modifiers::NONE, Key::Char('x'), Command::SwapColors),
    (Modifiers::NONE, Key::Char(']'), Command::LargerBrush),
    (Modifiers::NONE, Key::Char('['), Command::SmallerBrush),
    (CONTROL_SHIFT, Key::Char('n'), Command::AddDrawing),
];

type Keymap = ActionMap<Command>;

fn keymap(bindings: &[(Modifiers, Key, Command)]) -> Keymap {
    bindings
        .iter()
        .fold(ActionMap::new(), |map, (modifiers, key, command)| {
            map.bind(Chord::new(*modifiers, *key), *command)
        })
}

static KEYMAP: LazyLock<Keymap> = LazyLock::new(|| keymap(&BINDINGS));
static PAINT_KEYMAP: LazyLock<Keymap> = LazyLock::new(|| keymap(&PAINT_BINDINGS));

fn travel(action: Travel) -> Order {
    Order::History(HistoryOrder {
        action,
        steps: None,
        index: None,
        to: None,
        part: None,
    })
}

impl Command {
    pub(crate) fn pressed(modifiers: Modifiers, key: Key) -> Option<Command> {
        KEYMAP.resolve(modifiers, key).copied()
    }

    pub(crate) fn pressed_painting(modifiers: Modifiers, key: Key) -> Option<Command> {
        let own = PAINT_KEYMAP.resolve(modifiers, key).copied();
        own.or_else(|| Command::pressed(modifiers, key))
    }

    pub(crate) fn from_standard(standard: Standard) -> Option<Command> {
        Some(match standard {
            Standard::Undo => Command::Undo,
            Standard::Redo => Command::Redo,
            Standard::SelectAll => Command::SelectAll,
            Standard::SelectNone => Command::SelectNone,
            _ => return None,
        })
    }

    pub(crate) fn chord(self) -> Option<Chord> {
        KEYMAP
            .chord_for(&self)
            .or_else(|| PAINT_KEYMAP.chord_for(&self))
    }

    pub(crate) fn run(self, modeler: &mut Modeler) {
        match self {
            Command::New(body) => modeler.begin_new(body),
            Command::Open => modeler.choose_file(),
            Command::Save => modeler.save(),
            Command::SaveAs => modeler.save_as(),
            Command::Export => modeler.export(),
            Command::ConnectAssistants => {
                rikka_assist_connect::open(modeler_assistant::KIT.name(), tr!("modeler.title"));
            }
            Command::Close => modeler.ask_to_close(),
            Command::Undo => modeler.order(travel(Travel::Undo), |_, _| {}),
            Command::Redo => modeler.order(travel(Travel::Redo), |_, _| {}),
            Command::GoTo(workspace) => modeler.go_to(workspace),
            Command::EditMesh => modeler.toggle_editing(),
            Command::Kinds(mode) => modeler.pick_kind(mode),
            Command::Islands => modeler.habits.takes_islands = !modeler.habits.takes_islands,
            Command::LinkedHere => modeler.pick_linked_here(),
            Command::SelectAll => modeler.select(|mesh| mesh.select_all(SelectAction::Select)),
            Command::SelectNone => modeler.select(|mesh| mesh.select_all(SelectAction::Deselect)),
            Command::Invert => modeler.select(|mesh| mesh.select_all(SelectAction::Invert)),
            Command::More => modeler.select(|mesh| mesh.select_more(true)),
            Command::Less => modeler.select(|mesh| mesh.select_less(true)),
            Command::Linked => modeler.select(|mesh| mesh.select_linked(Default::default())),
            Command::Loops => modeler.select(|mesh| {
                mesh.select_edge_loops(WalkDelimit::empty());
            }),
            Command::Rings => modeler.select(|mesh| {
                mesh.select_edge_rings(WalkDelimit::empty());
            }),
            Command::Rims => modeler.select(|mesh| {
                mesh.select_boundary_loops(false, WalkDelimit::empty());
            }),
            Command::Broken => modeler.select(|mesh| {
                mesh.select_non_manifold(NonManifold::default());
            }),
            Command::Pick(tool) => modeler.tool = tool,
            Command::Begin(kind) => modeler.begin(kind),
            Command::CutLoop => modeler.cut_loop(),
            Command::Run(operation) => modeler.perform(operation),
            Command::Duplicate => modeler.duplicate(),
            Command::Delete => {
                let mode = modeler.mesh().map(|mesh| mesh.select_mode());
                modeler.perform(Operation::Delete(match mode {
                    Some(SelectMode::FACE) => Delete::Faces,
                    Some(SelectMode::EDGE) => Delete::Edges,
                    _ => Delete::Points,
                }));
            }
            Command::Hide => modeler.select_in(Ground::Model, |mesh| {
                mesh.hide_selected(false);
            }),
            Command::Reveal => modeler.select_in(Ground::Model, |mesh| {
                mesh.reveal(true);
            }),
            Command::Through => modeler.toggle_through(),
            Command::Mirror => modeler.habits.is_mirrored = !modeler.habits.is_mirrored,
            Command::Reach => modeler.toggle_reach(),
            Command::Frame => modeler.frame_picked(),
            Command::FrameAll => modeler.recenter(),
            Command::LieOn(under) => modeler.lie_on(under),
            Command::Stretch => modeler.toggle_stretch(),
            Command::TurnLayout => modeler.turn_layout(),
            Command::FlipLayout(axis) => modeler.flip_layout(axis),
            Command::PickColor => modeler.pick_color_here(),
            Command::SwapColors => modeler.swap_colors(),
            Command::LargerBrush => modeler.resize_brush(true),
            Command::SmallerBrush => modeler.resize_brush(false),
            Command::FillEverything => modeler.fill_everything(),
            Command::AddDrawing => modeler.add_drawing(),
            Command::PlainColors => modeler.toggle_shade(),
            Command::Look(look) => {
                modeler.scene.lock().look(look);
                request_frame();
            }
            Command::Flatten => {
                let mut scene = modeler.scene.lock();
                let is_flat = scene.is_flat();
                scene.flatten(!is_flat);
                drop(scene);
                request_frame();
            }
        }
    }

    pub(crate) fn enabled(self, modeler: &Modeler) -> bool {
        if modeler.asking.is_some() {
            return false;
        }
        let has_model = modeler.shown.is_some();
        let is_free = !modeler.is_moving() && !modeler.is_running();
        let edits = modeler.editing.is_some() && is_free;
        let on_model = modeler.ground() == Ground::Model;
        let is_laid = edits && modeler.layout().is_some();
        match self {
            Command::New(_) | Command::Open | Command::ConnectAssistants | Command::Close => true,
            Command::Save
            | Command::SaveAs
            | Command::Export
            | Command::FrameAll
            | Command::Look(_)
            | Command::Flatten => has_model,
            Command::Undo | Command::Redo | Command::GoTo(_) => has_model && is_free,
            Command::EditMesh => has_model && is_free && modeler.workspace == Workspace::Modelling,
            Command::Run(Operation::Lay(Lay::Unwrap { .. })) => edits && has_faces(modeler),
            Command::Run(Operation::Lay(Lay::Pack { .. } | Lay::EvenOut | Lay::Relax { .. })) => {
                is_laid
            }
            Command::Run(Operation::Lay(_)) | Command::TurnLayout | Command::FlipLayout(_) => {
                is_laid && modeler.has_picked()
            }
            Command::Islands | Command::LieOn(_) | Command::Stretch => is_laid,
            Command::Begin(Kind::Move | Kind::Turn | Kind::Scale) | Command::Hide => {
                edits && modeler.has_picked()
            }
            Command::Begin(_) | Command::Run(_) | Command::Duplicate | Command::Delete => {
                edits && on_model && modeler.has_picked()
            }
            Command::CutLoop => edits && on_model,
            Command::PickColor
            | Command::SwapColors
            | Command::LargerBrush
            | Command::SmallerBrush
            | Command::FillEverything
            | Command::AddDrawing
            | Command::PlainColors => modeler.paint.painting.is_some() && !modeler.lacks_uv(),
            Command::Pick(Tool::Brush | Tool::Eraser | Tool::Fill | Tool::Picker) => {
                modeler.paints()
            }
            Command::Through | Command::Mirror | Command::Reach | Command::Frame => has_model,
            _ => edits,
        }
    }

    /// Whether what the command switches is on.
    pub(crate) fn is_on(self, modeler: &Modeler) -> bool {
        match self {
            Command::GoTo(workspace) => modeler.workspace == workspace,
            Command::EditMesh => modeler.editing.is_some(),
            Command::Kinds(mode) => {
                !Command::Islands.is_on(modeler)
                    && modeler
                        .mesh()
                        .is_some_and(|mesh| mesh.select_mode() == mode)
            }
            Command::Islands => modeler.habits.takes_islands && modeler.layout().is_some(),
            Command::LieOn(under) => modeler.uv.under == under,
            Command::Stretch => modeler.uv.shows_stretch,
            Command::PlainColors => modeler.paint.shade == Shade::Plain,
            Command::Pick(tool) => modeler.tool == tool,
            Command::Through => modeler.habits.is_through,
            Command::Mirror => modeler.habits.is_mirrored,
            Command::Reach => modeler.habits.reach.is_some(),
            Command::Flatten => modeler.scene.lock().is_flat(),
            _ => false,
        }
    }

    pub(crate) fn tooltip(self, label: Label) -> Tooltip {
        Tooltip::new(label).shortcut(self.chord())
    }

    pub(crate) fn entry(self, label: Label, modeler: &Modeler) -> MenuItem {
        let item = menu_item(label)
            .enabled(self.enabled(modeler))
            .selected(self.is_on(modeler))
            .on_press(move |modeler: &mut Modeler| self.run(modeler));
        match self.chord() {
            Some(chord) => item.shortcut(chord.to_string()),
            None => item,
        }
    }

    pub(crate) fn button(
        self,
        symbol: MaterialSymbol,
        label: Label,
        modeler: &Modeler,
    ) -> ToolButton {
        tool_button(symbol, label)
            .enabled(self.enabled(modeler))
            .checked(self.is_on(modeler))
            .shortcut(self.chord())
            .on_press(move |modeler: &mut Modeler| self.run(modeler))
    }
}

pub(crate) const SEAM: Operation = Operation::Mark {
    mark: Mark::Seam,
    on: true,
};
pub(crate) const NO_SEAM: Operation = Operation::Mark {
    mark: Mark::Seam,
    on: false,
};
pub(crate) const SHARP: Operation = Operation::Mark {
    mark: Mark::Sharp,
    on: true,
};
pub(crate) const NO_SHARP: Operation = Operation::Mark {
    mark: Mark::Sharp,
    on: false,
};
pub(crate) const SMOOTH: Operation = Operation::Mark {
    mark: Mark::Smooth,
    on: true,
};
pub(crate) const FLAT: Operation = Operation::Mark {
    mark: Mark::Smooth,
    on: false,
};
