use std::collections::BTreeSet;

use proton_session::Failure;
use proton_vaults::{
    DecryptedItem, Entry, Folder, FolderAccess, FolderLimits, Location, create_folder,
    delete_folder, folder_access, folders, move_folder, move_items, rename_folder,
};
use rikka_app::prelude::*;
use rikka_proton_cache::Table;
use rikka_proton_pass::{ItemId, ShareId};
use rikka_ui::DragOffer;

use crate::pass::sheet::{FolderSheet, Moving, Task};
use crate::pass::{Pass, carry};
use crate::workspace::ProductState;

pub(crate) const EXPANDED: Table<Vec<Location>> = Table::new("app.pass.expanded");

impl Pass {
    pub(crate) fn folder_access(&self) -> FolderAccess {
        self.access.unwrap_or(FolderAccess {
            allowed: true,
            limits: FolderLimits::default(),
        })
    }

    pub(crate) fn toggle(&mut self, at: &Location) {
        self.expansion.toggle(at);
        self.persist_expansion();
    }

    pub(super) fn reveal(&mut self, at: &Location) {
        if self.expansion.reveal(self.vaults.folders(&at.share), at) {
            self.persist_expansion();
        }
    }

    pub(super) fn prune_expansion(&mut self) {
        let vaults = &self.vaults;
        let known = |at: &Location| {
            vaults.vault(&at.share).is_some()
                && (at.is_vault() || vaults.folders(&at.share).is_none() || vaults.exists(at))
        };
        if self.expansion.retain(known) {
            self.persist_expansion();
        }
    }

    fn persist_expansion(&self) {
        let staged = self
            .expanded
            .stage(self.expansion.locations().cloned().collect());
        self.spawn_blocking(move || staged.write(), |_: &mut Pass, ()| skip_view());
    }

    pub(crate) fn begin_folder(&mut self, parent: Location) {
        self.popup = None;
        self.sheet = Some(FolderSheet::new(Task::Create(parent), ""));
    }

    pub(crate) fn begin_rename(&mut self, at: Location) {
        self.popup = None;
        let name = self
            .vaults
            .folder(&at)
            .map(|folder| folder.name.clone())
            .unwrap_or_default();
        self.sheet = Some(FolderSheet::new(Task::Rename(at), &name));
    }

    pub(crate) fn begin_delete(&mut self, at: Location) {
        self.popup = None;
        self.sheet = Some(FolderSheet::new(Task::Delete(at), ""));
    }

    pub(crate) fn begin_relocate(&mut self, at: Location) {
        self.popup = None;
        self.sheet = Some(FolderSheet::new(Task::Relocate(at), ""));
    }

    pub(crate) fn begin_move_all(&mut self, from: Location) {
        self.popup = None;
        let entries = self
            .vaults
            .filed_in(&from)
            .iter()
            .map(|entry| (**entry).clone())
            .collect();
        self.sheet = Some(FolderSheet::new(
            Task::Move(Moving {
                entries,
                from: Some(from),
            }),
            "",
        ));
    }

    pub(crate) fn begin_move(&mut self) {
        self.popup = None;
        let Some(entry) = self.entry() else {
            return;
        };
        self.sheet = Some(FolderSheet::new(
            Task::Move(Moving {
                entries: vec![entry],
                from: None,
            }),
            "",
        ));
    }

    pub(crate) fn close_sheet(&mut self) {
        self.sheet = None;
    }

    pub(crate) fn keep_folder(&mut self) {
        let clients = self.clients.clone();
        let Some(sheet) = self.sheet.as_mut() else {
            return;
        };
        let name = sheet.named();
        if name.is_empty() {
            sheet.failed(Failure::new(tr!("proton.pass.needs-name").as_str()));
            return;
        }
        match sheet.task() {
            Task::Create(parent) => {
                let parent = parent.clone();
                sheet.working();
                self.spawn(
                    async move {
                        let client = clients.pass()?;
                        Ok(create_folder(&client, &parent, &name).await?)
                    },
                    |vault: &mut Pass, made: Result<Folder, Failure>| vault.made_folder(made),
                );
            }
            Task::Rename(at) => {
                let at = at.clone();
                let Some(folder) = at.folder.clone() else {
                    return;
                };
                let (share, kept) = (at.share.clone(), name.clone());
                sheet.working();
                self.spawn(
                    async move {
                        let client = clients.pass()?;
                        Ok(rename_folder(&client, &share, &folder, &name).await?)
                    },
                    move |vault: &mut Pass, done: Result<(), Failure>| match done {
                        Ok(()) => {
                            vault.vaults.rename_folder(&at, &kept);
                            vault.sheet = None;
                        }
                        Err(reason) => vault.sheet_failed(reason),
                    },
                );
            }
            Task::Delete(_) | Task::Relocate(_) | Task::Move(_) => skip_view(),
        }
    }

    fn made_folder(&mut self, made: Result<Folder, Failure>) {
        match made {
            Ok(folder) => {
                let parent = folder.parent_location();
                self.vaults.add_folder(folder);
                self.sheet = None;
                self.reveal(&parent);
                self.read_folders(&parent.share);
            }
            Err(reason) => self.sheet_failed(reason),
        }
    }

    pub(crate) fn drop_folder(&mut self) {
        let clients = self.clients.clone();
        let Some(sheet) = self.sheet.as_mut() else {
            return;
        };
        let Task::Delete(at) = sheet.task() else {
            skip_view();
            return;
        };
        let at = at.clone();
        let Some(folder) = at.folder.clone() else {
            return;
        };
        sheet.working();
        self.spawn(
            {
                let share = at.share.clone();
                async move {
                    let client = clients.pass()?;
                    Ok(delete_folder(&client, &share, &folder).await?)
                }
            },
            move |vault: &mut Pass, done: Result<(), Failure>| match done {
                Ok(()) => {
                    vault.sheet = None;
                    vault.vaults.remove_folder(&at);
                    vault.prune_expansion();
                    if vault.entry().is_none() {
                        vault.close();
                    }
                    vault.want_logos();
                    vault.read(&at.share);
                    vault.read_folders(&at.share);
                }
                Err(reason) => vault.sheet_failed(reason),
            },
        );
    }

    pub(crate) fn move_to(&mut self, at: usize) {
        let Some(target) = self.targets().get(at).map(|target| target.at.clone()) else {
            return;
        };
        let Some(sheet) = self.sheet.as_mut() else {
            return;
        };
        match sheet.task() {
            Task::Relocate(folder) => {
                let folder = folder.clone();
                sheet.working();
                self.relocate_folder(folder, target);
            }
            Task::Move(moving) => {
                let entries = moving.entries.clone();
                sheet.working();
                self.relocate_items(entries, target);
            }
            Task::Create(_) | Task::Rename(_) | Task::Delete(_) => skip_view(),
        }
    }

    fn relocate_folder(&mut self, folder: Location, into: Location) {
        let clients = self.clients.clone();
        let Some(id) = folder.folder.clone() else {
            return;
        };
        let parent = into.folder.clone();
        let share = folder.share.clone();
        self.spawn(
            async move {
                let client = clients.pass()?;
                Ok(move_folder(&client, &share, &id, parent.as_ref()).await?)
            },
            move |vault: &mut Pass, done: Result<(), Failure>| match done {
                Ok(()) => {
                    vault.sheet = None;
                    vault.reveal(&into);
                    vault.read_folders(&folder.share);
                }
                Err(reason) => vault.sheet_failed(reason),
            },
        );
    }

    pub(crate) fn drop_onto(&mut self, to: Location, offer: DragOffer) {
        let Some(entry) =
            carry::read(&offer).and_then(|(share, id)| self.vaults.entry(&share, &id).cloned())
        else {
            skip_view();
            return;
        };
        if entry.share == to.share && entry.folder == to.folder {
            skip_view();
            return;
        }
        self.relocate_items(vec![entry], to);
    }

    fn relocate_items(&mut self, entries: Vec<Entry>, to: Location) {
        let clients = self.clients.clone();
        let within: Vec<ItemId> = entries
            .iter()
            .filter(|entry| entry.share == to.share)
            .map(|entry| entry.id.clone())
            .collect();
        self.vaults.relocate(&to.share, &within, to.folder.as_ref());
        self.want_logos();

        let touched: BTreeSet<ShareId> = entries
            .iter()
            .map(|entry| entry.share.clone())
            .chain(std::iter::once(to.share.clone()))
            .collect();
        let across: Vec<(ShareId, ItemId)> = entries
            .iter()
            .filter(|entry| entry.share != to.share)
            .map(|entry| (entry.share.clone(), entry.id.clone()))
            .collect();
        let target = to.clone();

        self.spawn(
            async move {
                let client = clients.pass()?;
                Ok(move_items(&client, &entries, &target).await?)
            },
            move |vault: &mut Pass, moved: Result<Vec<DecryptedItem>, Failure>| {
                match moved {
                    Ok(arrived) => {
                        vault.sheet = None;
                        vault.arrived(&across, arrived);
                    }
                    Err(reason) => match vault.sheet.is_some() {
                        true => vault.sheet_failed(reason),
                        false => vault.error.set(reason),
                    },
                }
                for share in &touched {
                    vault.read(share);
                }
            },
        );
    }

    fn arrived(&mut self, across: &[(ShareId, ItemId)], arrived: Vec<DecryptedItem>) {
        let chosen_left = self
            .chosen
            .as_ref()
            .is_some_and(|chosen| across.contains(chosen));
        for (share, id) in across {
            self.vaults.remove(share, std::slice::from_ref(id));
        }
        let follow = match (chosen_left, arrived.as_slice()) {
            (true, [only]) => Some((only.entry.share.clone(), only.entry.id.clone())),
            _ => None,
        };
        for unlocked in arrived {
            self.vaults.put(unlocked);
        }
        if chosen_left {
            self.close();
        }
        if let Some((share, id)) = follow {
            self.chosen = Some((share.clone(), id.clone()));
            self.open(&share, &id);
        }
        self.want_logos();
    }

    fn sheet_failed(&mut self, reason: Failure) {
        match self.sheet.as_mut() {
            Some(sheet) => sheet.failed(reason),
            None => self.error.set(reason),
        }
    }

    pub(super) fn read_folders(&mut self, share: &ShareId) {
        let clients = self.clients.clone();
        let share_id = share.clone();
        self.spawn_keyed(
            format!("pass.folders.{share_id}"),
            async move {
                let client = clients.pass()?;
                folders(&client, &share_id)
                    .await
                    .map(|listed| (share_id, listed))
                    .map_err(Failure::from)
            },
            |vault: &mut Pass, listed: Result<(ShareId, Vec<Folder>), Failure>| match listed {
                Ok((share, listed)) => {
                    vault.vaults.set_folders(&share, listed);
                    vault.prune_expansion();
                    vault.want_logos();
                }
                Err(reason) => vault.error.set(reason),
            },
        );
    }

    pub(super) fn check_access(&mut self) {
        let clients = self.clients.clone();
        self.spawn_keyed(
            "pass.access",
            async move {
                let client = clients.pass()?;
                Ok(folder_access(&client).await?)
            },
            |vault: &mut Pass, access: Result<FolderAccess, Failure>| match access {
                Ok(access) => vault.access = Some(access),
                Err(reason) => vault.error.set(reason),
            },
        );
    }
}
