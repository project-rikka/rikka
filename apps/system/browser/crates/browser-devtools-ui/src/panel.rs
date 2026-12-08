use rikka_app::prelude::*;
use rikka_types::Choice;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Panel {
    #[default]
    Inspector,
    Console,
    Debugger,
    Network,
    StyleEditor,
    Performance,
    Memory,
    Storage,
    Accessibility,
    Application,
    Settings,
}

impl Panel {
    pub const TOOLS: [Panel; 10] = [
        Panel::Inspector,
        Panel::Console,
        Panel::Debugger,
        Panel::Network,
        Panel::StyleEditor,
        Panel::Performance,
        Panel::Memory,
        Panel::Storage,
        Panel::Accessibility,
        Panel::Application,
    ];

    #[must_use]
    pub fn title(self) -> Label {
        match self {
            Panel::Inspector => tr!("devtools.panel.inspector"),
            Panel::Console => tr!("devtools.panel.console"),
            Panel::Debugger => tr!("devtools.panel.debugger"),
            Panel::Network => tr!("devtools.panel.network"),
            Panel::StyleEditor => tr!("devtools.panel.style-editor"),
            Panel::Performance => tr!("devtools.panel.performance"),
            Panel::Memory => tr!("devtools.panel.memory"),
            Panel::Storage => tr!("devtools.panel.storage"),
            Panel::Accessibility => tr!("devtools.panel.accessibility"),
            Panel::Application => tr!("devtools.panel.application"),
            Panel::Settings => tr!("devtools.panel.settings"),
        }
    }

    #[must_use]
    pub fn symbol(self) -> MaterialSymbol {
        match self {
            Panel::Inspector => MaterialSymbol::CODE,
            Panel::Console => MaterialSymbol::TERMINAL,
            Panel::Debugger => MaterialSymbol::BUG_REPORT,
            Panel::Network => MaterialSymbol::SWAP_VERT,
            Panel::StyleEditor => MaterialSymbol::PALETTE,
            Panel::Performance => MaterialSymbol::SPEED,
            Panel::Memory => MaterialSymbol::MEMORY,
            Panel::Storage => MaterialSymbol::DATABASE,
            Panel::Accessibility => MaterialSymbol::ACCESSIBILITY_NEW,
            Panel::Application => MaterialSymbol::APPS,
            Panel::Settings => MaterialSymbol::SETTINGS,
        }
    }

    pub(crate) fn shortcut(self) -> Option<&'static str> {
        match self {
            Panel::Inspector => Some("Ctrl+Shift+C"),
            Panel::Console => Some("Ctrl+Shift+K"),
            Panel::Network => Some("Ctrl+Shift+E"),
            Panel::StyleEditor => Some("Shift+F7"),
            Panel::Storage => Some("Shift+F9"),
            Panel::Debugger
            | Panel::Performance
            | Panel::Memory
            | Panel::Accessibility
            | Panel::Application
            | Panel::Settings => None,
        }
    }
}

impl Choice for Panel {
    const ALL: &'static [Panel] = &Panel::TOOLS;

    fn slug(self) -> &'static str {
        match self {
            Panel::Inspector => "inspector",
            Panel::Console => "console",
            Panel::Debugger => "debugger",
            Panel::Network => "network",
            Panel::StyleEditor => "style-editor",
            Panel::Performance => "performance",
            Panel::Memory => "memory",
            Panel::Storage => "storage",
            Panel::Accessibility => "accessibility",
            Panel::Application => "application",
            Panel::Settings => "settings",
        }
    }
}
