use ade_turns::Touch;
use rikka_input::Chord;
use rikka_types::{Modifiers, PointerButton};

#[derive(Clone, Debug)]
pub(crate) enum MachineInput {
    PointerMove(u32, u32),
    PointerPress {
        button: PointerButton,
        at: (u32, u32),
        modifiers: Modifiers,
    },
    PointerRelease {
        button: PointerButton,
        at: (u32, u32),
    },
    Scroll {
        at: (u32, u32),
        across: f64,
        down: f64,
    },
    Key(Chord),
    Text(String),
}

impl MachineInput {
    pub(super) fn touch(&self) -> Option<Touch> {
        match self {
            MachineInput::PointerMove(..) => None,
            MachineInput::PointerPress { button, .. } => Some(Touch::Pressed(*button)),
            MachineInput::PointerRelease { button, .. } => Some(Touch::Released(*button)),
            MachineInput::Scroll { .. } | MachineInput::Key(_) | MachineInput::Text(_) => {
                Some(Touch::Used)
            }
        }
    }
}
