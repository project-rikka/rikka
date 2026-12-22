use rikka_engine_protocol::messages::menu_request::item::{Kind, Role};
use rikka_engine_protocol::messages::menu_request::{Item, Media};
use rikka_engine_protocol::messages::{MenuAnswer, MenuRequest, answer};
use rikka_types::Point;

use crate::runtime::requests::{Pending, RequestId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MenuMedia {
    #[default]
    None,
    Image,
    Video,
    Audio,
    Canvas,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuCommand(i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuRole {
    Suggestion,
    AddToDictionary,
    SaveLink,
    SaveImage,
    CopyImage,
    SaveMedia,
    PictureInPicture,
    Loop,
    Controls,
    CopyLinkToText,
    ReloadFrame,
    Inspect,
}

impl MenuRole {
    fn from_wire(role: Role) -> Option<MenuRole> {
        Some(match role {
            Role::None => return None,
            Role::Suggestion => MenuRole::Suggestion,
            Role::AddToDictionary => MenuRole::AddToDictionary,
            Role::SaveLink => MenuRole::SaveLink,
            Role::SaveImage => MenuRole::SaveImage,
            Role::CopyImage => MenuRole::CopyImage,
            Role::SaveMedia => MenuRole::SaveMedia,
            Role::PictureInPicture => MenuRole::PictureInPicture,
            Role::Loop => MenuRole::Loop,
            Role::Controls => MenuRole::Controls,
            Role::CopyLinkToText => MenuRole::CopyLinkToText,
            Role::ReloadFrame => MenuRole::ReloadFrame,
            Role::Inspect => MenuRole::Inspect,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineMenuItem {
    Command {
        command: MenuCommand,
        role: Option<MenuRole>,
        label: String,
        enabled: bool,
        checked: Option<bool>,
        icon: Option<Vec<u8>>,
        foreign: bool,
    },
    Submenu {
        label: String,
        items: Vec<EngineMenuItem>,
        icon: Option<Vec<u8>>,
        foreign: bool,
    },
    Title(String),
    Separator,
}

impl EngineMenuItem {
    fn from_wire(item: Item) -> Option<EngineMenuItem> {
        let icon = (!item.icon.is_empty()).then(|| item.icon.clone());
        Some(match item.kind() {
            Kind::Unspecified => return None,
            Kind::Separator => EngineMenuItem::Separator,
            Kind::Title => EngineMenuItem::Title(item.label),
            Kind::Submenu => EngineMenuItem::Submenu {
                label: item.label,
                items: items(item.items),
                icon,
                foreign: item.foreign,
            },
            kind @ (Kind::Command | Kind::Check | Kind::Radio) => EngineMenuItem::Command {
                command: MenuCommand(item.command),
                role: MenuRole::from_wire(item.role()),
                label: item.label,
                enabled: item.enabled,
                checked: (kind != Kind::Command).then_some(item.checked),
                icon,
                foreign: item.foreign,
            },
        })
    }

    #[must_use]
    pub fn is_foreign(&self) -> bool {
        match self {
            EngineMenuItem::Command { foreign, .. } => *foreign,
            EngineMenuItem::Submenu { foreign, items, .. } => {
                *foreign || items.iter().any(EngineMenuItem::is_foreign)
            }
            EngineMenuItem::Title(_) | EngineMenuItem::Separator => false,
        }
    }
}

fn items(items: Vec<Item>) -> Vec<EngineMenuItem> {
    items
        .into_iter()
        .filter_map(EngineMenuItem::from_wire)
        .collect()
}

#[derive(Debug)]
pub struct ContextMenu {
    pub at: Point,
    pub media: MenuMedia,
    pub link_uri: Option<String>,
    pub link_text: Option<String>,
    pub source_uri: Option<String>,
    pub selection: Option<String>,
    pub editable: bool,
    pub frame_uri: String,
    pub items: Vec<EngineMenuItem>,
    pending: Pending,
}

impl ContextMenu {
    pub(crate) fn new(request: MenuRequest, scale: f32, pending: Pending) -> ContextMenu {
        let filled = |text: String| (!text.is_empty()).then_some(text);
        let at = request.position.unwrap_or_default();
        ContextMenu {
            at: Point::new(at.x / scale, at.y / scale),
            media: match request.media() {
                Media::None => MenuMedia::None,
                Media::Image => MenuMedia::Image,
                Media::Video => MenuMedia::Video,
                Media::Audio => MenuMedia::Audio,
                Media::Canvas => MenuMedia::Canvas,
                Media::File | Media::Plugin => MenuMedia::Other,
            },
            link_uri: filled(request.link_url),
            link_text: filled(request.link_text),
            source_uri: filled(request.source_url),
            selection: filled(request.selection),
            editable: request.editable,
            frame_uri: request.frame_url,
            items: items(request.items),
            pending,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.pending.id()
    }

    pub fn choose(self, command: MenuCommand) {
        self.pending
            .answer(answer::Content::Menu(MenuAnswer { command: command.0 }));
    }

    pub fn dismiss(self) {
        drop(self);
    }
}
