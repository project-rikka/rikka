use rikka_assist::{Effect, KitTool};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Tool {
    Document,
    View,
    Measure,
    Adjust,
    Draw,
    Select,
    Layers,
    Transform,
    Objects,
    History,
    Save,
    Open,
    New,
}

pub(crate) static TOOLS: [KitTool; 13] = [
    KitTool {
        stem: "document",
        effect: Effect::ReadOnly,
        document: include_str!("../../../prompts/tools/document.md"),
        gist: &["document"],
    },
    KitTool {
        stem: "view",
        effect: Effect::ReadOnly,
        document: include_str!("../../../prompts/tools/view.md"),
        gist: &["document", "region"],
    },
    KitTool {
        stem: "measure",
        effect: Effect::ReadOnly,
        document: include_str!("../../../prompts/tools/measure.md"),
        gist: &["document"],
    },
    KitTool {
        stem: "adjust",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/adjust.md"),
        gist: &["name", "steps[].op"],
    },
    KitTool {
        stem: "draw",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/draw.md"),
        gist: &["name", "items[].tool"],
    },
    KitTool {
        stem: "select",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/select.md"),
        gist: &["name", "steps[].op"],
    },
    KitTool {
        stem: "layers",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/layers.md"),
        gist: &["name", "steps[].op"],
    },
    KitTool {
        stem: "transform",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/transform.md"),
        gist: &["name", "steps[].op"],
    },
    KitTool {
        stem: "objects",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/objects.md"),
        gist: &["name", "steps[].op"],
    },
    KitTool {
        stem: "history",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/history.md"),
        gist: &["action"],
    },
    KitTool {
        stem: "save",
        effect: Effect::Destructive,
        document: include_str!("../../../prompts/tools/save.md"),
        gist: &["path"],
    },
    KitTool {
        stem: "open",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/open.md"),
        gist: &["path"],
    },
    KitTool {
        stem: "new",
        effect: Effect::Additive,
        document: include_str!("../../../prompts/tools/new.md"),
        gist: &["width", "height"],
    },
];

impl Tool {
    pub(crate) const ALL: [Self; 13] = [
        Self::Document,
        Self::View,
        Self::Measure,
        Self::Adjust,
        Self::Draw,
        Self::Select,
        Self::Layers,
        Self::Transform,
        Self::Objects,
        Self::History,
        Self::Save,
        Self::Open,
        Self::New,
    ];

    pub(crate) fn stem(self) -> &'static str {
        TOOLS[self as usize].stem
    }
}
