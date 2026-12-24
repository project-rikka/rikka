use std::future::Future;
use std::pin::Pin;

use rikka_assist::{Guide, KitTool, guides, kit_tools};
use rikka_tool::Reply;

use crate::order::Order;

pub type ToolResponse = Pin<Box<dyn Future<Output = Result<Reply, String>> + Send>>;

pub trait ToolHost: Send + Sync + 'static {
    fn handle(&self, order: Order) -> ToolResponse;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Model,
    Measure,
    View,
    Check,
    Edit,
    Reference,
    History,
    New,
    Open,
    Save,
    Export,
}

pub(crate) static TOOLS: [KitTool; 11] = kit_tools! {
    "../../../prompts";
    "model": ReadOnly ["part", "list"];
    "measure": ReadOnly ["part"];
    "view": ReadOnly ["mode", "pose"];
    "check": ReadOnly ["parts"];
    "edit": Additive ["name"];
    "reference": Additive ["reference"];
    "history": Additive ["action"];
    "new": Destructive ["name"];
    "open": Destructive ["path"];
    "save": Destructive ["path"];
    "export": Destructive ["path"];
};

pub(crate) static GUIDES: [Guide; 5] = guides! {
    "../../../prompts";
    "shapes": "forms, editing surfaces, hair, how dense meshes should be";
    "clothes": "layers, fitting, clearing what sinks in, skirts, outfits";
    "rigging": "bones, weights, swinging parts, poses, morphs and expressions";
    "painting": "materials, UV maps, every kind of paint layer";
    "references": "working after pictures: hanging, comparing, projecting";
};

impl Tool {
    pub(crate) const ALL: [Tool; 11] = [
        Tool::Model,
        Tool::Measure,
        Tool::View,
        Tool::Check,
        Tool::Edit,
        Tool::Reference,
        Tool::History,
        Tool::New,
        Tool::Open,
        Tool::Save,
        Tool::Export,
    ];

    pub(crate) fn stem(self) -> &'static str {
        TOOLS[self as usize].stem
    }
}
