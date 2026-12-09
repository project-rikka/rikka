use rikka_mcp::protocol::ToolAnnotations;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    ReadOnly,
    Additive,
    Destructive,
}

impl Effect {
    pub(crate) fn annotations(self, title: &str) -> ToolAnnotations {
        ToolAnnotations {
            title: Some(title.to_owned()),
            read_only_hint: Some(self == Effect::ReadOnly),
            destructive_hint: (self != Effect::ReadOnly).then_some(self == Effect::Destructive),
            idempotent_hint: None,
            open_world_hint: Some(false),
        }
    }
}
