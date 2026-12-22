use rikka_assist::{Guide, KitTool, guides, kit_tools};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Tool {
    Scene,
    Inspect,
    Look,
    Nodes,
    Library,
    Render,
    Edit,
    Timeline,
    History,
    Import,
    RemoveFigure,
    New,
    Open,
    Save,
    Export,
}

pub(crate) static TOOLS: [KitTool; 15] = kit_tools! {
    "../../../prompts";
    "scene": ReadOnly [];
    "inspect": ReadOnly ["subject", "aspects[]"];
    "look": ReadOnly ["graph", "figure"];
    "nodes": ReadOnly ["graph", "search"];
    "library": ReadOnly ["shelf", "search"];
    "render": ReadOnly ["frames[]"];
    "edit": Additive ["name"];
    "timeline": Additive ["frame", "subject"];
    "history": Additive ["action"];
    "import": Additive ["files[].path"];
    "remove_figure": Destructive ["figure"];
    "new": Destructive [];
    "open": Destructive ["path"];
    "save": Destructive ["path"];
    "export": Destructive ["target", "path"];
};

pub(crate) static GUIDES: [Guide; 6] = guides! {
    "../../../prompts";
    "posing": "keying poses, joints with their limits, timing";
    "camera": "shots, keys, follows, cuts and camera items";
    "look": "light, sky, materials and post effects as node graphs";
    "cloth": "cloth, hair, physics, wind and outfits";
    "sound": "tracks, clips, fades and spatial sound";
    "items": "stages, accessories, screens and liquids";
};

impl Tool {
    pub(crate) const ALL: [Tool; 15] = [
        Tool::Scene,
        Tool::Inspect,
        Tool::Look,
        Tool::Nodes,
        Tool::Library,
        Tool::Render,
        Tool::Edit,
        Tool::Timeline,
        Tool::History,
        Tool::Import,
        Tool::RemoveFigure,
        Tool::New,
        Tool::Open,
        Tool::Save,
        Tool::Export,
    ];

    pub(crate) fn stem(self) -> &'static str {
        TOOLS[self as usize].stem
    }
}
