use rikka_assist::{Guide, KitTool, guides, kit_tools};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Tool {
    Document,
    View,
    Measure,
    Edit,
    History,
    Fonts,
    Open,
    New,
    Save,
    Close,
}

pub(crate) static TOOLS: [KitTool; 10] = kit_tools! {
    "../../../prompts";
    "document": ReadOnly ["document"];
    "view": ReadOnly ["document", "region"];
    "measure": ReadOnly ["document"];
    "edit": Additive ["name"];
    "history": Additive ["action"];
    "fonts": ReadOnly ["search"];
    "open": Additive ["path"];
    "new": Additive ["width", "height"];
    "save": Destructive ["path"];
    "close": Destructive ["document"];
};

pub(crate) static GUIDES: [Guide; 3] = guides! {
    "../../../prompts";
    "effects": "every effect of `adjust` with its parameters";
    "retouching": "the order and limits of a good photo edit";
    "drawing": "graphics, text and placed pictures";
};

impl Tool {
    pub(crate) const ALL: [Tool; 10] = [
        Tool::Document,
        Tool::View,
        Tool::Measure,
        Tool::Edit,
        Tool::History,
        Tool::Fonts,
        Tool::Open,
        Tool::New,
        Tool::Save,
        Tool::Close,
    ];

    pub(crate) fn stem(self) -> &'static str {
        TOOLS[self as usize].stem
    }
}
