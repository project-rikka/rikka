pub mod audit;
pub mod automod;
pub mod bans;
pub mod community;
pub mod docs;
pub mod expressions;
pub mod flow;
pub mod hooks;
pub mod invites;
pub mod members;
pub mod onboarding;
pub mod overview;
pub mod roles;
pub mod safety;
pub mod section;
pub mod upload;
pub mod widgets;

use std::collections::HashMap;

use discord_core::{
    AuditEntry, AuditQuery, AutomodRule, Ban, Integration, MemberPage, Onboarding, RoleId,
    SpaceEmoji, SpaceId, SpaceInvite, SpaceSettings, SpaceSound, SpaceSticker, Template, UserId,
    Vanity, Webhook, WelcomeScreen, Widget,
};
use rikka_app::prelude::*;

use crate::space_admin::roles::RoleTab;

pub use docs::Docs;
pub use roles::RoleDraft;
pub use section::Section;
pub use upload::Upload;

pub type Load<T> = Option<Result<T, String>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Edited<T> {
    pub original: T,
    pub draft: T,
}

impl<T: Clone + PartialEq> Edited<T> {
    pub(crate) fn new(value: T) -> Edited<T> {
        Edited {
            original: value.clone(),
            draft: value,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.original != self.draft
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub key: String,
    pub space: SpaceId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Images {
    pub icon: Option<Option<discord_core::ImageUpload>>,
    pub banner: Option<Option<discord_core::ImageUpload>>,
    pub splash: Option<Option<discord_core::ImageUpload>>,
}

impl Images {
    pub fn is_empty(&self) -> bool {
        self.icon.is_none() && self.banner.is_none() && self.splash.is_none()
    }
}

#[derive(State)]
pub struct SpaceAdmin {
    pub opened: Tracked<Option<Opened>>,
    pub section: Tracked<Section>,
    pub warned: Tracked<bool>,
    pub saving: Tracked<bool>,
    pub settings: Tracked<Load<Edited<SpaceSettings>>>,
    pub images: Tracked<Images>,
    pub role: Tracked<Option<Edited<RoleDraft>>>,
    pub role_tab: Tracked<RoleTab>,
    pub role_members: Tracked<Load<Vec<UserId>>>,
    pub role_counts: Tracked<Load<HashMap<RoleId, u32>>>,
    pub emojis: Tracked<Load<Vec<SpaceEmoji>>>,
    pub stickers: Tracked<Load<Vec<SpaceSticker>>>,
    pub sounds: Tracked<Load<Vec<SpaceSound>>>,
    pub hooks: Tracked<Load<Vec<Webhook>>>,
    pub integrations: Tracked<Load<Vec<Integration>>>,
    pub invites: Tracked<Load<Vec<SpaceInvite>>>,
    pub bans: Tracked<Load<Vec<Ban>>>,
    pub ban_filter: Tracked<String>,
    pub audit: Tracked<Load<Vec<AuditEntry>>>,
    pub audit_query: Tracked<AuditQuery>,
    pub audit_end: Tracked<bool>,
    pub templates: Tracked<Load<Vec<Template>>>,
    pub rules: Tracked<Load<Vec<AutomodRule>>>,
    pub rule: Tracked<Option<AutomodRule>>,
    pub members: Tracked<Load<MemberPage>>,
    #[untracked]
    member_query: String,
    pub widget: Tracked<Load<Edited<Widget>>>,
    pub vanity: Tracked<Load<Edited<Vanity>>>,
    pub welcome: Tracked<Load<Edited<WelcomeScreen>>>,
    pub onboarding: Tracked<Load<Edited<Onboarding>>>,
    pub prompt_at: Tracked<Option<usize>>,
    pub upload: Tracked<Option<Upload>>,
    pub renaming: Tracked<Option<u64>>,
    pub hook: Tracked<Option<Webhook>>,
    pub community_rules: Tracked<Option<discord_core::ChannelId>>,
    pub community_updates: Tracked<Option<discord_core::ChannelId>>,
    #[untracked]
    pub docs: Docs,
}

impl SpaceAdmin {
    pub(crate) fn new() -> SpaceAdmin {
        SpaceAdmin {
            opened: Tracked::new(None),
            section: Tracked::new(Section::default()),
            warned: Tracked::new(false),
            saving: Tracked::new(false),
            settings: Tracked::new(None),
            images: Tracked::new(Images::default()),
            role: Tracked::new(None),
            role_tab: Tracked::new(RoleTab::default()),
            role_members: Tracked::new(None),
            role_counts: Tracked::new(None),
            emojis: Tracked::new(None),
            stickers: Tracked::new(None),
            sounds: Tracked::new(None),
            hooks: Tracked::new(None),
            integrations: Tracked::new(None),
            invites: Tracked::new(None),
            bans: Tracked::new(None),
            ban_filter: Tracked::new(String::new()),
            audit: Tracked::new(None),
            audit_query: Tracked::new(AuditQuery::default()),
            audit_end: Tracked::new(false),
            templates: Tracked::new(None),
            rules: Tracked::new(None),
            rule: Tracked::new(None),
            members: Tracked::new(None),
            member_query: String::new(),
            widget: Tracked::new(None),
            vanity: Tracked::new(None),
            welcome: Tracked::new(None),
            onboarding: Tracked::new(None),
            prompt_at: Tracked::new(None),
            upload: Tracked::new(None),
            renaming: Tracked::new(None),
            hook: Tracked::new(None),
            community_rules: Tracked::new(None),
            community_updates: Tracked::new(None),
            docs: Docs::default(),
        }
    }

    pub fn opened(&self) -> Option<&Opened> {
        self.opened.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    pub fn section(&self) -> Section {
        *self.section
    }

    pub fn is_dirty(&self) -> bool {
        match *self.section {
            Section::Overview | Section::Safety | Section::Community => {
                !self.images.is_empty() || loaded_dirty(&self.settings)
            }
            Section::Roles => self.role.as_ref().is_some_and(Edited::is_dirty),
            Section::Widget => loaded_dirty(&self.widget),
            Section::Vanity => loaded_dirty(&self.vanity),
            Section::Welcome => loaded_dirty(&self.welcome),
            Section::Onboarding => loaded_dirty(&self.onboarding),
            _ => false,
        }
    }

    fn settings_original(&self) -> Option<&SpaceSettings> {
        match self.settings.as_ref()? {
            Ok(edited) => Some(&edited.original),
            Err(_) => None,
        }
    }

    pub fn edit_settings(&mut self, change: impl FnOnce(&mut SpaceSettings)) {
        if let Some(Ok(mut edited)) = (*self.settings).clone() {
            change(&mut edited.draft);
            self.settings.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }

    pub fn close(&mut self) {
        *self = SpaceAdmin::new();
    }
}

fn loaded_dirty<T: Clone + PartialEq>(load: &Load<Edited<T>>) -> bool {
    matches!(load, Some(Ok(edited)) if edited.is_dirty())
}

impl std::fmt::Debug for SpaceAdmin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SpaceAdmin")
            .field("opened", &*self.opened)
            .field("section", &*self.section)
            .finish_non_exhaustive()
    }
}
