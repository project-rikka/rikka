use discord_core::{Permissions, Role, RoleEdit, RoleId, UserId};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::space_admin::{Edited, SpaceAdmin};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RoleTab {
    #[default]
    Display,
    Permissions,
    Members,
}

impl RoleTab {
    pub const ALL: [RoleTab; 3] = [RoleTab::Display, RoleTab::Permissions, RoleTab::Members];

    pub fn title(self) -> Label {
        match self {
            RoleTab::Display => tr!("discord.admin.role-display"),
            RoleTab::Permissions => tr!("discord.admin.role-permissions"),
            RoleTab::Members => tr!("discord.admin.role-members"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleDraft {
    pub id: RoleId,
    pub name: String,
    pub color: Option<u32>,
    pub hoisted: bool,
    pub mentionable: bool,
    pub permissions: Permissions,
    pub emoji: Option<String>,
}

impl RoleDraft {
    pub fn of(role: &Role) -> RoleDraft {
        RoleDraft {
            id: role.id,
            name: role.name.clone(),
            color: role.color,
            hoisted: role.hoisted,
            mentionable: role.mentionable,
            permissions: role.permissions,
            emoji: role.emoji.clone(),
        }
    }
}

fn edits(original: &RoleDraft, draft: &RoleDraft) -> Vec<RoleEdit> {
    let mut edits = Vec::new();
    if original.name != draft.name {
        edits.push(RoleEdit::Name(draft.name.clone()));
    }
    if original.color != draft.color {
        edits.push(RoleEdit::Color(draft.color));
    }
    if original.hoisted != draft.hoisted {
        edits.push(RoleEdit::Hoist(draft.hoisted));
    }
    if original.mentionable != draft.mentionable {
        edits.push(RoleEdit::Mentionable(draft.mentionable));
    }
    if original.permissions != draft.permissions {
        edits.push(RoleEdit::Permissions(draft.permissions));
    }
    if original.emoji != draft.emoji {
        edits.push(RoleEdit::Emoji(draft.emoji.clone()));
    }
    edits
}

impl SpaceAdmin {
    pub fn edit_role(&mut self, change: impl FnOnce(&mut RoleDraft)) {
        if let Some(mut edited) = (*self.role).clone() {
            change(&mut edited.draft);
            self.role.set(Some(edited));
            self.warned.set(false);
        }
    }

    fn selected_role(&self) -> Option<RoleId> {
        self.role.as_ref().map(|edited| edited.draft.id)
    }

    fn select(&mut self, role: &Role) {
        self.docs.role_name.reset(&role.name);
        self.docs
            .role_emoji
            .reset(role.emoji.as_deref().unwrap_or_default());
        self.role.set(Some(Edited::new(RoleDraft::of(role))));
        self.role_members.set(None);
    }

    pub(super) fn reset_role(&mut self) {
        if let Some(edited) = (*self.role).clone() {
            self.docs.role_name.reset(&edited.original.name);
            self.docs
                .role_emoji
                .reset(edited.original.emoji.as_deref().unwrap_or_default());
            self.role.set(Some(Edited::new(edited.original)));
        }
    }
}

impl Chat {
    pub(super) fn load_role_counts(&mut self) {
        self.fetch(
            |client, space| async move { client.role_member_counts(&space).await },
            |admin, counts| admin.role_counts.set(Some(counts)),
        );
    }

    pub fn select_role(&mut self, role: &RoleId) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        if self.space_admin().is_dirty() {
            self.space_admin_mut().warn();
            return;
        }
        let Some(found) = self
            .linked(&key)
            .and_then(|linked| linked.role(&space, role))
            .cloned()
        else {
            return;
        };
        self.open_role(&found);
    }

    fn open_role(&mut self, role: &Role) {
        let Some((_, space)) = self.admin_target() else {
            return;
        };
        self.space_admin_mut().select(role);
        if role.is_everyone(&space) {
            return;
        }
        let role = role.id;
        self.fetch(
            move |client, space| async move { client.role_members(&space, &role).await },
            move |admin, users| {
                if admin.selected_role() == Some(role) {
                    admin.role_members.set(Some(users));
                }
            },
        );
    }

    pub fn create_role(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let name = tr!("discord.admin.new-role").to_string();
        self.act(
            &key,
            move |client| {
                let name = name.clone();
                async move { client.create_role(&space, &name).await }
            },
            move |chat: &mut Chat, role: Role| {
                if chat.admin_for(space).is_some() && !chat.space_admin().is_dirty() {
                    chat.open_role(&role);
                }
            },
        );
    }

    pub fn swap_roles(&mut self, order: &[RoleId], from: usize, to: usize) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let (Some(first), Some(second)) = (order.get(from).copied(), order.get(to).copied()) else {
            return;
        };
        let positions = self.linked(&key).and_then(|linked| {
            Some((
                linked.role(&space, &first)?.position,
                linked.role(&space, &second)?.position,
            ))
        });
        let Some((first_at, second_at)) = positions else {
            return;
        };
        let moves = vec![(first, second_at), (second, first_at)];
        self.act(
            &key,
            move |client| {
                let moves = moves.clone();
                async move { client.move_roles(&space, moves).await }
            },
            |_: &mut Chat, ()| {},
        );
    }

    pub(super) fn save_role(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(edited) = self.space_admin().role.as_ref().cloned() else {
            return;
        };
        let changes = edits(&edited.original, &edited.draft);
        let sent = edited.draft;
        self.space_admin_mut().saving.set(true);
        self.attempt(
            &key,
            move |client| {
                let (changes, role) = (changes.clone(), sent.id);
                async move { client.edit_role(&space, &role, changes).await }
            },
            move |chat: &mut Chat, saved: Option<()>| {
                chat.admin_saved(space);
                if saved.is_some()
                    && let Some(admin) = chat.admin_for(space)
                    && let Some(mut edited) = (*admin.role).clone()
                    && edited.draft.id == sent.id
                {
                    edited.original = sent.clone();
                    admin.role.set(Some(edited));
                }
            },
        );
    }

    pub fn ask_delete_role(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(edited) = self.space_admin().role.as_ref().cloned() else {
            return;
        };
        let role = edited.original.id;
        self.confirm(
            crate::manage::Prompt {
                title: tr!("discord.admin.delete-role-title").to_string(),
                body: tr!(
                    "discord.admin.delete-role-body",
                    name = edited.original.name.as_str()
                )
                .to_string(),
                accept: tr!("discord.manage.delete").to_string(),
            },
            move |chat: &mut Chat| {
                chat.act(
                    &key,
                    move |client| async move { client.delete_role(&space, &role).await },
                    move |chat: &mut Chat, ()| {
                        if let Some(admin) = chat.admin_for(space)
                            && admin.selected_role() == Some(role)
                        {
                            admin.role.set(None);
                        }
                    },
                );
            },
        );
    }

    pub fn change_role_member(&mut self, role: &RoleId, user: &UserId, granted: bool) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let (role, user) = (*role, *user);
        self.act(
            &key,
            move |client| async move { client.grant_role(&space, &user, &role, granted).await },
            move |chat: &mut Chat, ()| {
                if let Some(admin) = chat.admin_for(space)
                    && admin.selected_role() == Some(role)
                    && let Some(Ok(mut users)) = (*admin.role_members).clone()
                {
                    users.retain(|known| *known != user);
                    if granted {
                        users.push(user);
                    }
                    admin.role_members.set(Some(Ok(users)));
                }
            },
        );
    }
}
