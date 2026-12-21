use std::sync::Arc;

use discord_client::Link;
use discord_core::{Account, Area, SavedAccount, Update, User};
use rikka_app::prelude::*;
use social_kit::ViewId;

use crate::account::LinkedAccount;
use crate::chat::Chat;

const RESUME: &str = "discord-resume";
const UPDATES: &str = "discord-updates";
const SIGN_OUT: &str = "discord-sign-out";

impl Chat {
    pub fn start(&mut self) {
        self.listen_for_notices();
        self.watch_krisp();
        for saved in self.accounts.all().to_vec() {
            self.resume(&saved);
        }
    }

    pub fn switch(&mut self, key: &str) {
        self.here_mut().sidebar.close_menu();
        if self.current_key() == Some(key) {
            return;
        }
        if self.is_linked(key) {
            self.here_mut().error_message.set(None);
            self.choose(key);
            return;
        }
        let Some(saved) = self.accounts.find(key).cloned() else {
            return;
        };
        let view = self.here_mut();
        view.error_message.set(None);
        view.pending_account.set(Some(saved.key.clone()));
        view.current.set(None);
        unscoped(|| self.resume(&saved));
    }

    pub fn retry(&mut self) {
        let Some(saved) = self.pending_account().cloned() else {
            return;
        };
        self.here_mut().error_message.set(None);
        unscoped(|| self.resume(&saved));
    }

    pub fn sign_out(&mut self, key: &str) {
        self.here_mut().sidebar.close_menu();
        let key = key.to_owned();
        unscoped(|| {
            if let Some(linked) = self.linked(&key) {
                let client = linked.client().clone();
                let name = linked.account().name.clone();
                spawn_keyed(
                    (SIGN_OUT, key.clone()),
                    async move { client.sign_out().await },
                    move |result: discord_core::Result<()>| {
                        if let Err(error) = result {
                            tracing::warn!("failed to sign out {name} remotely: {error}");
                        }
                        skip_view();
                    },
                );
            }
            self.forget(&key);
        });
    }

    pub fn forget(&mut self, key: &str) {
        cancel(resume_key(key));
        self.connection_error.remove(key);
        self.preferences.forget_account(key);
        if let Err(error) = self.accounts.forget(key) {
            tracing::warn!("failed to forget a Discord account: {error}");
        }
        self.alerts.forget_account(key);
        self.forget_unalerted_messages();
        self.alerted.changed();
        self.unlink(key);
        for view in self.views.values_mut() {
            if view.pending_account.as_deref() == Some(key) {
                view.pending_account.set(None);
            }
        }
        for id in self.views_without_account() {
            act_keyed(id, Chat::view_mut, Chat::switch_to_next_account);
        }
    }

    fn views_without_account(&self) -> Vec<ViewId> {
        self.views
            .iter()
            .filter(|(_, view)| view.current.is_none() && view.pending_account.is_none())
            .map(|(id, _)| *id)
            .collect()
    }

    pub(crate) fn resumed(&mut self, saved: &SavedAccount, resumed: Result<Option<Link>, String>) {
        if self.accounts.find(&saved.key).is_none() {
            return;
        }
        match resumed {
            Ok(Some(link)) => {
                self.connection_error.remove(&saved.key);
                self.describe(&saved.key, &link.account);
                self.link(&saved.key, link);
                let waiting: Vec<ViewId> = self
                    .views
                    .iter()
                    .filter(|(_, view)| {
                        view.pending_account.as_deref() == Some(saved.key.as_str())
                            || (view.current.is_none()
                                && view.pending_account.is_none()
                                && !view.signing.is_open())
                    })
                    .map(|(id, _)| *id)
                    .collect();
                for id in waiting {
                    let key = saved.key.clone();
                    act_keyed(id, Chat::view_mut, move |chat: &mut Chat| chat.choose(&key));
                }
            }
            Ok(None) => {
                let caption = tr!(
                    "discord.accounts.expired",
                    name = saved.account.name.as_str()
                )
                .to_string();
                for view in self.views.values_mut() {
                    if view.pending_account.as_deref() == Some(saved.key.as_str())
                        || view.current.as_deref() == Some(saved.key.as_str())
                    {
                        view.error_message.set(Some(caption.clone()));
                    }
                }
                self.forget(&saved.key);
            }
            Err(reason) => {
                tracing::warn!("{} unreachable: {reason}", saved.account.name);
                for view in self.views.values_mut() {
                    if view.pending_account.as_deref() == Some(saved.key.as_str()) {
                        view.error_message.set(Some(reason.clone()));
                    }
                }
                self.connection_error.insert(saved.key.clone(), reason);
            }
        }
    }

    pub fn connected(&mut self, key: String, link: Link) {
        self.here_mut().error_message.set(None);
        self.connection_error.remove(&key);
        let saved_keys: Vec<String> = self
            .accounts
            .all()
            .iter()
            .map(|known| known.key.clone())
            .collect();
        let replaced: Vec<String> = self
            .links
            .iter()
            .map(|linked| linked.key().to_owned())
            .filter(|linked| !saved_keys.contains(linked))
            .collect();
        unscoped(|| {
            for replaced_key in replaced {
                self.unlink(&replaced_key);
            }
            self.link(&key, link);
        });
        self.choose(&key);
    }

    pub(crate) fn apply_update(&mut self, key: &str, update: Update) {
        let update = match update {
            Update::Notify(notice) => {
                self.notice(key, notice);
                return;
            }
            update => update,
        };
        if matches!(update, Update::ChannelGone(_) | Update::SpaceGone(_)) {
            for id in self.views_of(key) {
                if let Some(view) = self.views.get_mut(&id) {
                    view.forget(key, &update);
                }
            }
        }
        let me = match &update {
            Update::Me(me) => Some(me.clone()),
            Update::Ready(ready) => Some(ready.me.clone()),
            _ => None,
        };
        let arrived = match &update {
            Update::Space(space) => Some(space.id),
            _ => None,
        };
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        let areas = linked.apply(update);
        if let Some(me) = me {
            self.describe(key, &account_of(&me));
        }
        if areas.contains(&Area::Everything) {
            for id in self.views_of(key) {
                act_keyed(id, Chat::view_mut, Chat::arrive);
            }
        }
        if let Some(space) = arrived {
            for id in self.views_of(key) {
                let key = key.to_owned();
                act_keyed(id, Chat::view_mut, move |chat: &mut Chat| {
                    chat.space_arrived(&key, &space);
                });
            }
        }
    }

    pub fn resume(&mut self, saved: &SavedAccount) {
        let discord = Arc::clone(&self.discord);
        let folder = self.accounts.folder(&saved.key);
        let saved = saved.clone();
        spawn_keyed(
            resume_key(&saved.key),
            async move {
                discord
                    .resume(&folder)
                    .await
                    .map_err(|error| error.to_string())
            },
            move |chat: &mut Chat, resumed: Result<Option<Link>, String>| {
                chat.resumed(&saved, resumed);
            },
        );
    }

    pub fn link(&mut self, key: &str, link: Link) {
        let (linked, updates) = LinkedAccount::new(key, link);
        match self.links.iter().position(|existing| existing.key() == key) {
            Some(at) => self.links[at] = linked,
            None => self.links.push(linked),
        }
        self.joined.changed();
        let account = key.to_owned();
        stream_keyed(
            updates_key(key),
            updates,
            move |chat: &mut Chat, update: Update| chat.apply_update(&account, update),
        );
    }

    fn unlink(&mut self, key: &str) {
        cancel(updates_key(key));
        let before = self.links.len();
        self.links.retain(|linked| linked.key() != key);
        if self.links.len() == before {
            return;
        }
        self.joined.changed();
        if self.calls.seat().is_some_and(|seat| seat.key == key) {
            self.leave_voice();
        }
        for id in self.views_of(key) {
            act_keyed(id, Chat::view_mut, Chat::close_overlays);
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(None);
            }
        }
    }

    pub(crate) fn switch_to_next_account(&mut self) {
        if let Some(next) = self.links.first().map(|linked| linked.key().to_owned()) {
            self.choose(&next);
            return;
        }
        let next = self.accounts.current().cloned();
        if let Some(next) = next {
            self.here_mut().pending_account.set(Some(next.key.clone()));
            if !self.connection_error.contains_key(&next.key) {
                return;
            }
            unscoped(|| self.resume(&next));
        }
    }

    pub fn choose(&mut self, key: &str) {
        if !self.is_linked(key) {
            return;
        }
        let view = self.here_mut();
        view.pending_account.set(None);
        view.current.set(Some(key.to_owned()));
        if let Err(error) = self.accounts.choose(key) {
            tracing::warn!("failed to save current account: {error}");
        }
        self.arrive();
    }

    fn describe(&mut self, key: &str, account: &Account) {
        if let Some(linked) = self.linked_mut(key) {
            linked.describe(account.clone());
        }
        let changed = self
            .accounts
            .find(key)
            .is_some_and(|known| known.account != *account);
        if changed
            && let Err(error) = self
                .accounts
                .update(key, |saved| saved.account = account.clone())
        {
            tracing::warn!("failed to save account: {error}");
        }
    }
}

fn account_of(me: &User) -> Account {
    Account {
        id: me.id,
        name: me.name().to_owned(),
        avatar: me.avatar.as_ref().map(|picture| picture.url_for_size(128)),
    }
}

fn resume_key(key: &str) -> (&'static str, String) {
    (RESUME, key.to_owned())
}

fn updates_key(key: &str) -> (&'static str, String) {
    (UPDATES, key.to_owned())
}
