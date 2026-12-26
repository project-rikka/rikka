use ade_thread::Call;
use ade_tools::{Inspection, ToolAction};
use rikka_ui::MaterialSymbol;

use crate::tally::CallKind;

#[derive(Debug)]
pub struct CallSummary<'a> {
    pub name: String,
    pub symbol: MaterialSymbol,
    pub kind: CallKind,
    pub gist: Option<String>,
    pub action: ToolAction<'a>,
    pub pictures: bool,
}

pub trait SummarizeCall: 'static {
    fn summarize<'a>(&self, call: &'a Call) -> CallSummary<'a>;

    /// Whether calls of `tool` show what they did in full, and so never fold into a run.
    fn stands_alone(&self, tool: &str) -> bool;
}

#[must_use]
pub fn symbol(action: &ToolAction<'_>) -> MaterialSymbol {
    match action {
        ToolAction::Command { .. } => MaterialSymbol::TERMINAL,
        ToolAction::Inspect { look, .. } => match look.inspection() {
            Inspection::Read => MaterialSymbol::DESCRIPTION,
            Inspection::Search => MaterialSymbol::MANAGE_SEARCH,
            Inspection::List => MaterialSymbol::FOLDER_OPEN,
        },
        ToolAction::View { .. } => MaterialSymbol::IMAGE,
        ToolAction::Write { .. } => MaterialSymbol::EDIT_DOCUMENT,
        ToolAction::Edit { .. } => MaterialSymbol::DIFFERENCE,
        ToolAction::Job { .. } => MaterialSymbol::PENDING_ACTIONS,
        ToolAction::Action { .. } | ToolAction::Operate(_) => MaterialSymbol::COMPUTER,
        ToolAction::Search { .. } => MaterialSymbol::TRAVEL_EXPLORE,
        ToolAction::Fetch { .. } => MaterialSymbol::PUBLIC,
        ToolAction::Ask { .. } => MaterialSymbol::LIVE_HELP,
        ToolAction::Tool { .. } | ToolAction::Unknown => MaterialSymbol::CONSTRUCTION,
    }
}
