pub mod alerts;
pub mod calls;
pub mod configure;
pub mod linking;
pub mod manage;
pub mod me;
pub mod menus;
pub mod nav;
pub mod people;
pub mod rail;
pub mod screens;
pub mod signing;
pub mod spaces;

use std::collections::HashMap;
use std::sync::Arc;

use discord_client::Discord;
use discord_core::{ChannelId, SavedAccount, SpaceId, UserId};
use discord_preferences::{Appearance, Preferences};
use discord_voice::{Krisp, KrispState};
use rikka_account_book::Accounts;
use rikka_app::prelude::*;
use social_kit::{Alerts, ViewId};
use social_surface::{Opener, Translations, views};

use crate::account::{LinkedAccount, Location, Navigation, Scope};
use crate::channel_admin::ChannelAdmin;
use crate::conversation::Conversation;
use crate::friends::Friends;
use crate::manage::Manage;
use crate::member_menu::{MemberMenu, MemberTarget};
use crate::menus::Menus;
use crate::notices::Notices;
use crate::profile::Profiles;
use crate::screen::Screens;
use crate::settings::Settings;
use crate::sidebar::Sidebar;
use crate::signing::Signing;
use crate::space_admin::SpaceAdmin;
use crate::space_sheet::SpaceSheet;
use crate::voice::Calls;

pub use manage::now_ms;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    SignIn,
    Connecting,
    Desk,
}

const OUTSIDE: &str = "a Discord view handler runs inside its view's scope";
const CONVERSATION_LEAST: f32 = 360.0;
const ALERTS_KEPT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Breadth {
    Narrow,
    Medium,
    Wide,
}

impl Breadth {
    pub fn of(width: f32) -> Breadth {
        let medium = CONVERSATION_LEAST + crate::members::WIDTH;
        if width >= crate::rail::WIDTH + crate::sidebar::WIDTH + medium {
            Breadth::Wide
        } else if width >= medium {
            Breadth::Medium
        } else {
            Breadth::Narrow
        }
    }
}

#[derive(State)]
pub struct DiscordView {
    pub current: Tracked<Option<String>>,
    pub pending_account: Tracked<Option<String>>,
    pub error_message: Tracked<Option<String>>,
    pub thread: Tracked<bool>,
    breadth: Tracked<Breadth>,
    #[untracked]
    pub places: HashMap<String, Navigation>,
    moved: Revision,
    #[untracked]
    pub rail_place: Place,
    #[untracked]
    pub members_place: Place,
    #[state]
    pub signing: Signing,
    #[state]
    pub sidebar: Sidebar,
    #[state]
    pub conversation: Conversation,
    #[state]
    pub profiles: Profiles,
    #[state]
    pub member_menu: MemberMenu,
    #[state]
    pub friends: Friends,
    #[state]
    pub space_sheet: SpaceSheet,
    #[state]
    pub settings: Settings,
    #[state]
    pub menus: Menus,
    #[state]
    pub manage: Manage,
    #[state]
    pub space_admin: SpaceAdmin,
    #[state]
    pub channel_admin: ChannelAdmin,
}

impl DiscordView {
    pub(crate) fn new(current: Option<String>, opener: Opener) -> DiscordView {
        DiscordView {
            current: Tracked::new(current),
            pending_account: Tracked::new(None),
            error_message: Tracked::new(None),
            thread: Tracked::new(false),
            breadth: Tracked::new(Breadth::Wide),
            places: HashMap::new(),
            moved: Revision::new(),
            rail_place: Place::new(),
            members_place: Place::new(),
            signing: Signing::new(),
            sidebar: Sidebar::new(),
            conversation: Conversation::new(opener),
            profiles: Profiles::new(),
            member_menu: MemberMenu::new(),
            friends: Friends::new(),
            space_sheet: SpaceSheet::new(),
            settings: Settings::new(),
            menus: Menus::new(),
            manage: Manage::new(),
            space_admin: SpaceAdmin::new(),
            channel_admin: ChannelAdmin::new(),
        }
    }

    pub(crate) fn resized(&mut self, width: f32) {
        let breadth = Breadth::of(width);
        if breadth != *self.breadth {
            self.breadth.set(breadth);
        }
    }

    pub fn fits_members(&self) -> bool {
        let least = match *self.thread {
            true => Breadth::Medium,
            false => Breadth::Wide,
        };
        *self.breadth >= least
    }

    fn navigation(&self) -> Option<&Navigation> {
        self.moved.read();
        self.places.get(self.current.as_deref()?)
    }

    pub fn forget(&mut self, key: &str, gone: &discord_core::Update) {
        let Some(navigation) = self.places.get_mut(key) else {
            return;
        };
        let moved = match gone {
            discord_core::Update::ChannelGone(channel) => navigation.forget_channel(channel),
            discord_core::Update::SpaceGone(space) => navigation.forget_space(space),
            _ => false,
        };
        if moved {
            self.moved.changed();
        }
    }
}

impl std::fmt::Debug for DiscordView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DiscordView")
            .field("current", &*self.current)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rendering {
    pub desk: fn() -> Element,
    pub call_strip: fn(&Chat) -> Option<Element>,
}

#[derive(State)]
pub struct Chat {
    #[untracked]
    pub(crate) rendering: Rendering,
    #[untracked]
    pub opener: Opener,
    #[untracked]
    pub(crate) views: HashMap<ViewId, DiscordView>,
    pub shown: Revision,
    #[untracked]
    pub alerts: Alerts,
    #[untracked]
    pub(crate) alerted_messages: HashMap<String, alerts::Sent>,
    pub(crate) alerted: Revision,
    #[untracked]
    discord: Arc<Discord>,
    #[untracked]
    pub krisp: Krisp,
    pub krisp_state: Tracked<KrispState>,
    pub accounts: Tracked<Accounts<SavedAccount>>,
    preferences: Tracked<Preferences>,
    pub appearance: Tracked<Appearance>,
    #[untracked]
    pub links: Vec<LinkedAccount>,
    pub joined: Revision,
    pub connection_error: Tracked<HashMap<String, String>>,
    pub(crate) trouble: Tracked<Option<String>>,
    #[untracked]
    notices: Notices,
    #[untracked]
    pub focused: bool,
    #[untracked]
    pub quiet: bool,
    #[untracked]
    pub translations: Translations,
    #[state]
    pub calls: Calls,
    #[state]
    pub screens: Screens,
}

impl Chat {
    pub fn new(
        rendering: Rendering,
        opener: Opener,
        discord: Arc<Discord>,
        krisp: Krisp,
        accounts: Accounts<SavedAccount>,
        preferences: Preferences,
        translations: Translations,
    ) -> Chat {
        Chat {
            rendering,
            opener,
            views: HashMap::new(),
            shown: Revision::new(),
            alerts: Alerts::new(ALERTS_KEPT),
            alerted_messages: HashMap::new(),
            alerted: Revision::new(),
            discord,
            krisp_state: Tracked::new(krisp.state()),
            krisp,
            accounts: Tracked::new(accounts),
            appearance: Tracked::new(preferences.appearance()),
            preferences: Tracked::new(preferences),
            links: Vec::new(),
            joined: Revision::new(),
            connection_error: Tracked::new(HashMap::new()),
            trouble: Tracked::new(None),
            notices: Notices::default(),
            focused: true,
            quiet: false,
            translations,
            calls: Calls::new(),
            screens: Screens::new(),
        }
    }

    pub(crate) fn view_mut(chat: &mut Chat, id: ViewId) -> Option<&mut DiscordView> {
        chat.views.get_mut(&id)
    }

    pub(crate) fn here_id() -> ViewId {
        views::here_id(OUTSIDE)
    }

    pub fn here(&self) -> &DiscordView {
        views::here(&self.views, OUTSIDE)
    }

    pub(crate) fn here_mut(&mut self) -> &mut DiscordView {
        views::here_mut(&mut self.views, OUTSIDE)
    }

    pub(crate) fn views_of(&self, key: &str) -> Vec<ViewId> {
        views::of_account(&self.views, key, |view| view.current.as_deref())
    }

    pub fn location(&self) -> Location {
        self.here()
            .navigation()
            .map_or_else(Location::home, |navigation| navigation.location().clone())
    }

    pub(crate) fn last_in(&self, scope: &Scope) -> Option<ChannelId> {
        self.here().navigation()?.last_in(scope).copied()
    }

    pub fn is_unfolded(&self, folder: &str) -> bool {
        self.here()
            .navigation()
            .is_some_and(|navigation| navigation.is_unfolded(folder))
    }

    pub(crate) fn go_to(&mut self, location: Location) -> bool {
        let view = self.here_mut();
        let Some(key) = view.current.as_ref().cloned() else {
            return false;
        };
        let moved = view.places.entry(key).or_default().go(location);
        if moved {
            view.moved.changed();
        }
        moved
    }

    pub(crate) fn toggle_folder_here(&mut self, folder: &str) {
        let view = self.here_mut();
        let Some(key) = view.current.as_ref().cloned() else {
            return;
        };
        view.places.entry(key).or_default().toggle_folder(folder);
        view.moved.changed();
    }

    pub fn links(&self) -> &[LinkedAccount] {
        self.joined.read();
        &self.links
    }

    pub fn member_menu(&self) -> &MemberMenu {
        &self.here().member_menu
    }

    pub fn open_member_menu(&mut self, user: &UserId, space: Option<&SpaceId>, anchor: Anchor) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        self.close_profiles();
        self.here_mut().member_menu.show(MemberTarget {
            key,
            user: *user,
            space: space.cloned(),
            anchor,
            over_profile: false,
        });
    }

    pub fn close_member_menu(&mut self) {
        self.here_mut().member_menu.close();
    }

    pub fn friends(&self) -> &Friends {
        &self.here().friends
    }

    pub(crate) fn close_overlays(&mut self) {
        self.close_profiles();
        self.here_mut().member_menu.close();
        self.here_mut().sidebar.close_menu();
        self.here_mut().space_sheet.close();
        self.here_mut().menus.close();
    }

    pub fn space_admin(&self) -> &SpaceAdmin {
        &self.here().space_admin
    }

    pub(crate) fn space_admin_mut(&mut self) -> &mut SpaceAdmin {
        &mut self.here_mut().space_admin
    }

    pub fn channel_admin(&self) -> &ChannelAdmin {
        &self.here().channel_admin
    }

    pub(crate) fn channel_admin_mut(&mut self) -> &mut ChannelAdmin {
        &mut self.here_mut().channel_admin
    }

    pub fn escape(&mut self) {
        if self.here_mut().manage.mfa().is_some() {
            self.cancel_mfa();
            return;
        }
        if self.here_mut().manage.prompt().is_some() {
            self.answer_prompt(false);
            return;
        }
        if self.here_mut().manage.alert().is_some() {
            self.here_mut().manage.dismiss_alert();
            return;
        }
        if self.here_mut().manage.dialog().is_some() {
            self.here_mut().manage.close();
            return;
        }
        if self.here_mut().menus.shown().is_some() {
            self.here_mut().menus.close();
            return;
        }
        if self.here_mut().member_menu.shown().is_some() {
            self.here_mut().member_menu.close();
            return;
        }
        if self.here_mut().channel_admin.is_open() {
            self.close_channel_admin();
            return;
        }
        if self.here_mut().space_admin.is_open() {
            self.close_space_admin();
            return;
        }
        if self.here_mut().settings.is_open() {
            self.close_settings();
            return;
        }
        if self.here_mut().space_sheet.is_open() {
            self.here_mut().space_sheet.close();
            return;
        }
        self.close_overlays();
    }

    pub fn stage(&self) -> Stage {
        if self.here().signing.is_open() {
            return Stage::SignIn;
        }
        if self.current().is_some() {
            return Stage::Desk;
        }
        match self.here().pending_account.is_some() {
            true => Stage::Connecting,
            false => Stage::SignIn,
        }
    }

    pub fn accounts(&self) -> &Accounts<SavedAccount> {
        &self.accounts
    }

    pub fn error_message(&self) -> Option<&str> {
        self.here()
            .error_message
            .as_deref()
            .or(self.trouble.as_deref())
    }

    pub fn connection_error(&self, key: &str) -> Option<&str> {
        self.connection_error.get(key).map(String::as_str)
    }

    pub fn pending_account(&self) -> Option<&SavedAccount> {
        self.here()
            .pending_account
            .as_deref()
            .and_then(|key| self.accounts.find(key))
    }

    pub fn current_key(&self) -> Option<&str> {
        self.here().current.as_deref()
    }

    pub fn current(&self) -> Option<&LinkedAccount> {
        let key = self.here().current.as_deref()?;
        self.linked(key)
    }

    pub fn linked(&self, key: &str) -> Option<&LinkedAccount> {
        self.joined.read();
        self.links.iter().find(|linked| linked.key() == key)
    }

    pub(crate) fn linked_mut(&mut self, key: &str) -> Option<&mut LinkedAccount> {
        self.links.iter_mut().find(|linked| linked.key() == key)
    }

    pub fn is_linked(&self, key: &str) -> bool {
        self.linked(key).is_some()
    }

    pub(crate) fn has_links(&self) -> bool {
        self.joined.read();
        !self.links.is_empty()
    }

    pub fn has_desk(&self) -> bool {
        self.has_links() || self.here().pending_account.is_some()
    }

    pub fn signing(&self) -> &Signing {
        &self.here().signing
    }

    pub fn sidebar(&self) -> &Sidebar {
        &self.here().sidebar
    }

    pub fn rail_place(&self) -> &Place {
        &self.here().rail_place
    }

    pub fn members_place(&self) -> &Place {
        &self.here().members_place
    }

    pub fn conversation(&self) -> &Conversation {
        &self.here().conversation
    }

    pub(crate) fn conversation_mut(&mut self) -> &mut Conversation {
        &mut self.here_mut().conversation
    }

    pub fn dismiss_trouble(&mut self) {
        self.here_mut().error_message.set(None);
        self.trouble.set(None);
    }
}

impl std::fmt::Debug for Chat {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Chat")
            .field("views", &self.views.len())
            .field("links", &self.links)
            .finish_non_exhaustive()
    }
}
