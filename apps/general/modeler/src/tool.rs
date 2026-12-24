use modeler_session::Kind;
use rikka_app::prelude::*;

/// What a press on the model does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Tool {
    #[default]
    Select,
    Move,
    Turn,
    Scale,
    Extrude,
    Inset,
    Bevel,
    LoopCut,
    Brush,
    Eraser,
    Fill,
    Picker,
}

impl Tool {
    pub(crate) const ALL: [Tool; 8] = [
        Tool::Select,
        Tool::Move,
        Tool::Turn,
        Tool::Scale,
        Tool::Extrude,
        Tool::Inset,
        Tool::Bevel,
        Tool::LoopCut,
    ];

    /// The tools that work on a UV map.
    pub(crate) const LAYOUT: [Tool; 4] = [Tool::Select, Tool::Move, Tool::Turn, Tool::Scale];

    /// The tools that paint.
    pub(crate) const PAINT: [Tool; 4] = [Tool::Brush, Tool::Eraser, Tool::Fill, Tool::Picker];

    pub(crate) fn symbol(self) -> MaterialSymbol {
        match self {
            Tool::Select => MaterialSymbol::ARROW_SELECTOR_TOOL,
            Tool::Move => MaterialSymbol::OPEN_WITH,
            Tool::Turn => MaterialSymbol::ROTATE_RIGHT,
            Tool::Scale => MaterialSymbol::OPEN_IN_FULL,
            Tool::Extrude => MaterialSymbol::UPLOAD,
            Tool::Inset => MaterialSymbol::SELECT_ALL,
            Tool::Bevel => MaterialSymbol::ROUNDED_CORNER,
            Tool::LoopCut => MaterialSymbol::SPLITSCREEN,
            Tool::Brush => MaterialSymbol::BRUSH,
            Tool::Eraser => MaterialSymbol::INK_ERASER,
            Tool::Fill => MaterialSymbol::FORMAT_COLOR_FILL,
            Tool::Picker => MaterialSymbol::COLORIZE,
        }
    }

    pub(crate) fn name(self) -> Label {
        match self {
            Tool::Select => tr!("modeler.tool.select"),
            Tool::Move => tr!("modeler.tool.move"),
            Tool::Turn => tr!("modeler.tool.turn"),
            Tool::Scale => tr!("modeler.tool.scale"),
            Tool::Extrude => tr!("modeler.tool.extrude"),
            Tool::Inset => tr!("modeler.tool.inset"),
            Tool::Bevel => tr!("modeler.tool.bevel"),
            Tool::LoopCut => tr!("modeler.tool.loop_cut"),
            Tool::Brush => tr!("modeler.tool.brush"),
            Tool::Eraser => tr!("modeler.tool.erase"),
            Tool::Fill => tr!("modeler.tool.fill"),
            Tool::Picker => tr!("modeler.tool.pick_color"),
        }
    }

    /// The movement a press with this tool starts. Loop cuts need an edge first.
    pub(crate) fn kind(self) -> Option<Kind> {
        Some(match self {
            Tool::Select
            | Tool::LoopCut
            | Tool::Brush
            | Tool::Eraser
            | Tool::Fill
            | Tool::Picker => return None,
            Tool::Move => Kind::Move,
            Tool::Turn => Kind::Turn,
            Tool::Scale => Kind::Scale,
            Tool::Extrude => Kind::Extrude,
            Tool::Inset => Kind::Inset,
            Tool::Bevel => Kind::Bevel,
        })
    }

    pub(crate) fn has_gizmo(self) -> bool {
        matches!(self, Tool::Move | Tool::Turn | Tool::Scale)
    }
}
