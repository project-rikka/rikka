use crate::effort::Effort;
use crate::vendor::Vendor;

const MIN_THINKING_BUDGET: u32 = 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MessagesDialect {
    #[default]
    Anthropic,
    Compatible,
}

impl MessagesDialect {
    pub(crate) fn vendor(self) -> Vendor {
        match self {
            MessagesDialect::Anthropic => Vendor::Anthropic,
            MessagesDialect::Compatible => Vendor::AnthropicCompatible,
        }
    }

    pub(super) fn defers_tools(self) -> bool {
        self == MessagesDialect::Anthropic
    }

    pub(super) fn adapts_thinking(self) -> bool {
        self == MessagesDialect::Anthropic
    }
}

pub(super) fn thinking_budget(effort: Effort, ceiling: u32) -> Option<u32> {
    let percent: u64 = match effort {
        Effort::Off => return None,
        Effort::Minimal | Effort::Low => 20,
        Effort::Medium => 50,
        Effort::High => 80,
        Effort::XHigh | Effort::Max => 95,
    };
    let share = u32::try_from(u64::from(ceiling) * percent / 100).unwrap_or(u32::MAX);
    let budget = share.max(MIN_THINKING_BUDGET);
    (budget < ceiling).then_some(budget)
}
