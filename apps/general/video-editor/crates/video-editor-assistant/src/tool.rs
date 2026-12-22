use rikka_assist::{Guide, KitTool, guides, kit_tools};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Tool {
    Project,
    Media,
    Shots,
    Listen,
    View,
    Edit,
    Show,
    History,
    Fonts,
    Save,
    Open,
    New,
    Export,
}

pub(crate) static TOOLS: [KitTool; 13] = kit_tools! {
    "../../../prompts";
    "project": ReadOnly ["clip"];
    "media": ReadOnly ["paths"];
    "shots": ReadOnly ["media"];
    "listen": ReadOnly ["source"];
    "view": ReadOnly ["source", "at"];
    "edit": Additive ["name"];
    "show": Additive ["at"];
    "history": Additive ["action"];
    "fonts": ReadOnly ["search"];
    "save": Destructive ["path"];
    "open": Destructive ["path"];
    "new": Destructive [];
    "export": Destructive ["target", "path"];
};

pub(crate) static GUIDES: [Guide; 4] = guides! {
    "../../../prompts";
    "editing": "cutting, B-roll, titles, captions and sound levels";
    "animation": "keyable properties, presets and easings";
    "transitions": "every transition with its settings";
    "effects": "every effect with its parameters";
};

impl Tool {
    pub(crate) const ALL: [Tool; 13] = [
        Tool::Project,
        Tool::Media,
        Tool::Shots,
        Tool::Listen,
        Tool::View,
        Tool::Edit,
        Tool::Show,
        Tool::History,
        Tool::Fonts,
        Tool::Save,
        Tool::Open,
        Tool::New,
        Tool::Export,
    ];

    pub(crate) fn stem(self) -> &'static str {
        TOOLS[self as usize].stem
    }
}
