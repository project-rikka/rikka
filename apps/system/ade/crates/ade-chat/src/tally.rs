use ade_tools::{Inspection, ToolAction};
use rikka_ui::{Label, tr};

const BETWEEN: &str = " · ";

/// What a call counts as in the line that sums up a run of calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallKind {
    Read,
    Search,
    List,
    Command,
    Picture,
    WebSearch,
    WebPage,
    Computer,
    Job,
    Agent,
    Skill,
    Named(String),
}

impl CallKind {
    #[must_use]
    pub fn of(action: &ToolAction<'_>, name: &str) -> CallKind {
        match action {
            ToolAction::Command { .. } => CallKind::Command,
            ToolAction::Inspect { look, .. } => match look.inspection() {
                Inspection::Read => CallKind::Read,
                Inspection::Search => CallKind::Search,
                Inspection::List => CallKind::List,
            },
            ToolAction::View { .. } => CallKind::Picture,
            ToolAction::Search { .. } => CallKind::WebSearch,
            ToolAction::Fetch { .. } => CallKind::WebPage,
            ToolAction::Operate(_) => CallKind::Computer,
            ToolAction::Job { .. } => CallKind::Job,
            ToolAction::Write { .. }
            | ToolAction::Edit { .. }
            | ToolAction::Ask { .. }
            | ToolAction::Action { .. }
            | ToolAction::Tool { .. }
            | ToolAction::Unknown => CallKind::Named(name.to_owned()),
        }
    }

    fn counted(&self, count: usize) -> Label {
        let count = count as i64;
        match self {
            CallKind::Read => tr!("chat.calls.read", count = count),
            CallKind::Search => tr!("chat.calls.search", count = count),
            CallKind::List => tr!("chat.calls.list", count = count),
            CallKind::Command => tr!("chat.calls.command", count = count),
            CallKind::Picture => tr!("chat.calls.picture", count = count),
            CallKind::WebSearch => tr!("chat.calls.web-search", count = count),
            CallKind::WebPage => tr!("chat.calls.web-page", count = count),
            CallKind::Computer => tr!("chat.calls.computer", count = count),
            CallKind::Job => tr!("chat.calls.job", count = count),
            CallKind::Agent => tr!("chat.calls.agent", count = count),
            CallKind::Skill => tr!("chat.calls.skill", count = count),
            CallKind::Named(name) => {
                tr!("chat.calls.named", name = name.as_str(), count = count)
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tally {
    counts: Vec<(CallKind, usize)>,
    failed: usize,
}

impl Tally {
    pub(crate) fn add(&mut self, kind: &CallKind, failed: bool) {
        match self.counts.iter_mut().find(|(counted, _)| counted == kind) {
            Some((_, count)) => *count += 1,
            None => self.counts.push((kind.clone(), 1)),
        }
        self.failed += usize::from(failed);
    }

    pub(crate) fn summary(&self) -> String {
        self.counts
            .iter()
            .map(|(kind, count)| kind.counted(*count).to_string())
            .collect::<Vec<_>>()
            .join(BETWEEN)
    }

    pub(crate) fn failures(&self) -> Option<Label> {
        (self.failed > 0).then(|| tr!("chat.calls.failed", count = self.failed as i64))
    }
}
