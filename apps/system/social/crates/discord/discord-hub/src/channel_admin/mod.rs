pub mod flow;
pub mod links;
pub mod permissions;

use discord_core::{
    ChannelId, ChannelKind, ChannelSettings, OverwriteTarget, SpaceInvite, Webhook,
};
use rikka_app::prelude::*;

use crate::space_admin::{Edited, Load};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Overview,
    Permissions,
    Invites,
    Integrations,
    Delete,
}

impl Section {
    pub fn available(kind: ChannelKind) -> Vec<Section> {
        match kind {
            ChannelKind::Category => vec![Section::Overview, Section::Permissions, Section::Delete],
            _ => vec![
                Section::Overview,
                Section::Permissions,
                Section::Invites,
                Section::Integrations,
                Section::Delete,
            ],
        }
    }

    pub fn title(self) -> Label {
        match self {
            Section::Overview => tr!("discord.channel-admin.overview"),
            Section::Permissions => tr!("discord.channel-admin.permissions"),
            Section::Invites => tr!("discord.channel-admin.invites"),
            Section::Integrations => tr!("discord.channel-admin.integrations"),
            Section::Delete => tr!("discord.channel-admin.delete"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub key: String,
    pub channel: ChannelId,
}

#[derive(State)]
pub struct ChannelAdmin {
    pub opened: Tracked<Option<Opened>>,
    pub section: Tracked<Section>,
    pub warned: Tracked<bool>,
    pub saving: Tracked<bool>,
    pub settings: Tracked<Load<Edited<ChannelSettings>>>,
    pub target: Tracked<Option<OverwriteTarget>>,
    pub invites: Tracked<Load<Vec<SpaceInvite>>>,
    pub hooks: Tracked<Load<Vec<Webhook>>>,
    #[untracked]
    pub name: TextDocument,
    #[untracked]
    pub topic: TextDocument,
}

impl ChannelAdmin {
    pub(crate) fn new() -> ChannelAdmin {
        ChannelAdmin {
            opened: Tracked::new(None),
            section: Tracked::new(Section::default()),
            warned: Tracked::new(false),
            saving: Tracked::new(false),
            settings: Tracked::new(None),
            target: Tracked::new(None),
            invites: Tracked::new(None),
            hooks: Tracked::new(None),
            name: TextDocument::new(""),
            topic: TextDocument::new(""),
        }
    }

    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        matches!(self.settings.as_ref(), Some(Ok(edited)) if edited.is_dirty())
    }

    pub fn draft(&self) -> Option<&ChannelSettings> {
        match self.settings.as_ref()? {
            Ok(edited) => Some(&edited.draft),
            Err(_) => None,
        }
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut ChannelSettings)) {
        if let Some(Ok(mut edited)) = (*self.settings).clone() {
            change(&mut edited.draft);
            self.settings.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }
}

impl std::fmt::Debug for ChannelAdmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChannelAdmin")
            .field("opened", &*self.opened)
            .field("section", &*self.section)
            .finish_non_exhaustive()
    }
}
