use rikka_engine_protocol::messages::command_extension::Command;
use rikka_engine_protocol::messages::{self as wire, ClickExtension, CommandExtension, to_engine};

use crate::runtime::Runtime;
use crate::session::Session;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub required: bool,
    pub allowed_in_private: bool,
    pub options_uri: Option<String>,
    pub homepage_uri: Option<String>,
    pub icon: Option<Vec<u8>>,
}

impl From<wire::Extension> for Extension {
    fn from(extension: wire::Extension) -> Extension {
        let filled = |text: String| (!text.is_empty()).then_some(text);
        Extension {
            id: extension.extension,
            name: extension.name,
            version: extension.version,
            description: extension.description,
            enabled: extension.enabled,
            required: extension.required,
            allowed_in_private: extension.allowed_incognito,
            options_uri: filled(extension.options_url),
            homepage_uri: filled(extension.homepage_url),
            icon: (!extension.icon.is_empty()).then_some(extension.icon),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionAction {
    pub extension: String,
    pub title: String,
    pub enabled: bool,
    pub icon: Option<Vec<u8>>,
}

impl From<wire::ExtensionAction> for ExtensionAction {
    fn from(action: wire::ExtensionAction) -> ExtensionAction {
        ExtensionAction {
            extension: action.extension,
            title: action.title,
            enabled: action.enabled,
            icon: (!action.icon.is_empty()).then_some(action.icon),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtensionCommand {
    Enable,
    Disable,
    Uninstall,
    AllowInPrivate(bool),
}

impl Runtime {
    pub fn command_extension(&self, id: impl Into<String>, command: ExtensionCommand) {
        let command = match command {
            ExtensionCommand::Enable => Command::Enable,
            ExtensionCommand::Disable => Command::Disable,
            ExtensionCommand::Uninstall => Command::Uninstall,
            ExtensionCommand::AllowInPrivate(true) => Command::AllowIncognito,
            ExtensionCommand::AllowInPrivate(false) => Command::ForbidIncognito,
        };
        self.send(to_engine::Message::CommandExtension(CommandExtension {
            extension: id.into(),
            command: command.into(),
        }));
    }
}

impl Session {
    pub fn click_extension(&self, id: impl Into<String>) {
        let extension = id.into();
        self.order(move |tab| {
            to_engine::Message::ClickExtension(ClickExtension { tab, extension })
        });
    }
}
