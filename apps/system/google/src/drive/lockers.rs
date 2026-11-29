use std::sync::Arc;

use google_drive::{File, Locker, Sealing};
use google_locker::{Keyfile, LockerKey, PASSPHRASE_LEAST};
use rikka_app::prelude::*;
use zeroize::Zeroizing;

use crate::drive::{DriveState, keys, view};

#[derive(Debug)]
pub(crate) struct Unlock {
    pub(crate) passphrase: TextDocument,
    pub(crate) refusal: Option<String>,
    pub(crate) busy: bool,
}

#[derive(Debug)]
pub(crate) struct Form {
    pub(crate) purpose: Purpose,
    pub(crate) name: TextDocument,
    pub(crate) current: TextDocument,
    pub(crate) passphrase: TextDocument,
    pub(crate) confirm: TextDocument,
    pub(crate) refusal: Option<String>,
    pub(crate) busy: bool,
    pub(crate) key: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Create { parent: String },
    Renew { locker: String },
}

type Passphrase = Zeroizing<String>;
type Keyfiles = Vec<(File, Keyfile)>;

impl Default for Unlock {
    fn default() -> Unlock {
        Unlock {
            passphrase: TextDocument::new(""),
            refusal: None,
            busy: false,
        }
    }
}

impl Form {
    fn new(purpose: Purpose, key: u64) -> Form {
        Form {
            name: TextDocument::new(tr!("google.drive.locker.name")),
            purpose,
            current: TextDocument::new(""),
            passphrase: TextDocument::new(""),
            confirm: TextDocument::new(""),
            refusal: None,
            busy: false,
            key,
        }
    }
}

impl DriveState {
    pub(crate) fn locked(&self) -> Option<&str> {
        self.unlocked.read();
        self.location
            .locker()
            .filter(|locker| !self.lockers.contains_key(*locker))
    }

    pub(crate) fn is_recalling(&self) -> bool {
        self.unlocked.read();
        self.locked()
            .is_some_and(|locker| self.recalling.contains(locker))
    }

    pub(crate) fn unlock_state(&self) -> &Unlock {
        self.unlocked.read();
        &self.unlock
    }

    pub(crate) fn form(&self) -> Option<&Form> {
        self.formed.read();
        self.form.as_ref()
    }

    pub(crate) fn is_unlocked_here(&self) -> bool {
        self.unlocked.read();
        self.location
            .locker()
            .is_some_and(|locker| self.lockers.contains_key(locker))
    }

    pub(super) fn locker_of(&self, file: &File) -> Option<&Locker> {
        self.lockers.get(file.held_by()?)
    }

    pub(super) fn reveal(&self, files: Vec<File>) -> Vec<File> {
        files
            .into_iter()
            .filter(|file| file.sealing() != Some(Sealing::Keyfile))
            .map(
                |file| match file.locker().and_then(|locker| self.lockers.get(locker)) {
                    Some(locker) => locker.reveal(file),
                    None => file,
                },
            )
            .collect()
    }

    pub(super) fn recall_keys(&mut self, files: &[File]) {
        let Some(session) = &self.session else {
            return;
        };
        let wanted: Vec<String> = files
            .iter()
            .filter(|file| file.is_sealed())
            .filter_map(File::locker)
            .chain(self.location.locker())
            .filter(|locker| {
                !self.lockers.contains_key(*locker) && !self.recalled.contains(*locker)
            })
            .map(str::to_owned)
            .collect();
        for locker in wanted {
            if !self.recalled.insert(locker.clone()) {
                continue;
            }
            self.recalling.insert(locker.clone());
            let folder = session.folder.clone();
            spawn(
                async move {
                    let kept = keys::kept(&folder, &locker).await;
                    (locker, kept)
                },
                DriveState::key_recalled,
            );
        }
    }

    fn key_recalled(
        &mut self,
        (locker, recalled): (String, rikka_account_book::Result<Option<LockerKey>>),
    ) {
        self.recalling.remove(&locker);
        self.unlocked.changed();
        match recalled {
            Ok(Some(key)) => self.adopt(key),
            Ok(None) => {}
            Err(error) => tracing::warn!("failed to read an encrypted folder key: {error}"),
        }
    }

    pub(crate) fn unlock(&mut self) {
        let (Some(session), Some(locker)) = (&self.session, self.locked().map(str::to_owned))
        else {
            return;
        };
        if self.unlock.busy {
            return;
        }
        let passphrase = Passphrase::new(self.unlock.passphrase.text());
        self.unlock.busy = true;
        self.unlock.refusal = None;
        self.unlocked.changed();
        let drive = session.drive.clone();
        spawn(
            async move { (drive.keyfiles(&locker).await, passphrase) },
            |drive: &mut DriveState,
             (fetched, passphrase): (google_drive::Result<Keyfiles>, Passphrase)| {
                match fetched {
                    Ok(keyfiles) => spawn_blocking(
                        move || opened(&keyfiles, &passphrase),
                        DriveState::passphrase_tried,
                    ),
                    Err(error) => drive.unlock_refused(view::failure(&error)),
                }
            },
        );
    }

    fn passphrase_tried(&mut self, tried: google_locker::Result<LockerKey>) {
        match tried {
            Ok(key) => {
                self.unlock = Unlock::default();
                self.unlocked.changed();
                self.keep_key(&key);
                self.adopt(key);
            }
            Err(error) => self.unlock_refused(view::locker_failure(&error)),
        }
    }

    fn unlock_refused(&mut self, refusal: String) {
        self.unlock.busy = false;
        self.unlock.refusal = Some(refusal);
        self.unlocked.changed();
    }

    fn keep_key(&self, key: &LockerKey) {
        let Some(session) = &self.session else {
            return;
        };
        let (folder, key) = (session.folder.clone(), key.clone());
        spawn(
            async move { keys::keep(&folder, &key).await },
            |_: &mut DriveState, kept: rikka_account_book::Result<()>| {
                if let Err(error) = kept {
                    tracing::warn!("failed to keep an encrypted folder key: {error}");
                }
                skip_view();
            },
        );
    }

    fn adopt(&mut self, key: LockerKey) {
        let Some(session) = &self.session else {
            return;
        };
        let locker = Locker::new(session.drive.clone(), key, Arc::clone(&session.types));
        self.lockers.insert(locker.id().to_owned(), locker);
        self.unlocked.changed();
        let files = self.rows.iter().map(|row| row.file.clone()).collect();
        self.arrange(files);
    }

    pub(crate) fn lock_here(&mut self) {
        self.close_menu();
        let (Some(session), Some(locker)) = (&self.session, self.location.locker()) else {
            return;
        };
        let locker = locker.to_owned();
        if self.transfer.is_some() || self.edits.is_settling(&locker) {
            return self.notify(tr!("google.drive.locker.busy").to_string());
        }
        if self.lockers.remove(&locker).is_none() {
            return;
        }
        self.edits.forget_locker(&locker);
        self.recalled.insert(locker.clone());
        let held: Vec<String> = self
            .rows
            .iter()
            .filter(|row| row.file.held_by() == Some(locker.as_str()))
            .map(|row| row.file.id.clone())
            .collect();
        let mut thumbnails = self.thumbnails.borrow_mut();
        for id in &held {
            thumbnails.remove(id);
            self.wanted.remove(id);
        }
        drop(thumbnails);
        self.back.retain(|place| !place.holds(&locker));
        self.forward.retain(|place| !place.holds(&locker));
        let outside = self.location.outside(&locker);
        let (folder, shelf, forgotten) = (
            session.folder.clone(),
            session.shelf.clone(),
            locker.clone(),
        );
        spawn(
            async move { keys::forget(&folder, &forgotten).await },
            |_: &mut DriveState, forgotten: rikka_account_book::Result<()>| {
                if let Err(error) = forgotten {
                    tracing::warn!("failed to forget an encrypted folder key: {error}");
                }
                skip_view();
            },
        );
        spawn_blocking(
            move || shelf.forget_locker(&locker),
            |drive: &mut DriveState, wiped: google_drive::Result<()>| {
                if let Err(error) = wiped {
                    tracing::warn!("failed to wipe decrypted Drive files: {error}");
                }
                drive.drop_lost_thumbnails();
                skip_view();
            },
        );
        self.unlocked.changed();
        *self.location = outside;
        self.arrived();
    }

    pub(crate) fn ask_new_locker(&mut self) {
        self.close_menu();
        let Some(parent) = self
            .location
            .folder()
            .filter(|_| self.location.locker().is_none())
        else {
            return;
        };
        self.open_form(Purpose::Create {
            parent: parent.to_owned(),
        });
    }

    pub(crate) fn ask_new_passphrase(&mut self) {
        self.close_menu();
        let Some(locker) = self.location.locker().filter(|_| self.is_unlocked_here()) else {
            return;
        };
        self.open_form(Purpose::Renew {
            locker: locker.to_owned(),
        });
    }

    fn open_form(&mut self, purpose: Purpose) {
        self.forms += 1;
        let form = Form::new(purpose, self.forms);
        if matches!(form.purpose, Purpose::Create { .. }) {
            let length = form.name.text().len();
            form.name.select(0, length);
        }
        self.form = Some(form);
        self.formed.changed();
    }

    pub(crate) fn cancel_form(&mut self) {
        if self.form.as_ref().is_some_and(|form| form.busy) {
            return;
        }
        self.form = None;
        self.formed.changed();
    }

    pub(crate) fn submit_form(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let Some(form) = self.form.as_mut().filter(|form| !form.busy) else {
            return;
        };
        let passphrase = Passphrase::new(form.passphrase.text());
        let refusal = if passphrase.chars().count() < PASSPHRASE_LEAST {
            Some(tr!("google.drive.locker.short", least = PASSPHRASE_LEAST).to_string())
        } else if *passphrase != form.confirm.text() {
            Some(tr!("google.drive.locker.mismatch").to_string())
        } else if matches!(form.purpose, Purpose::Create { .. })
            && form.name.text().trim().is_empty()
        {
            Some(tr!("google.drive.locker.unnamed").to_string())
        } else {
            None
        };
        form.refusal = refusal;
        if form.refusal.is_some() {
            self.formed.changed();
            return;
        }
        form.busy = true;
        let drive = session.drive.clone();
        match form.purpose.clone() {
            Purpose::Create { parent } => {
                let name = form.name.text().trim().to_owned();
                spawn_blocking(
                    move || (Keyfile::create(&passphrase), parent, name),
                    DriveState::keyfile_created,
                );
            }
            Purpose::Renew { locker } => {
                let current = Passphrase::new(form.current.text());
                spawn(
                    async move { (drive.keyfiles(&locker).await, current, passphrase) },
                    DriveState::keyfile_renewing,
                );
            }
        }
        self.formed.changed();
    }

    fn keyfile_created(
        &mut self,
        (created, parent, name): (google_locker::Result<(Keyfile, LockerKey)>, String, String),
    ) {
        let Some(session) = &self.session else {
            return;
        };
        let (keyfile, key) = match created {
            Ok(created) => created,
            Err(error) => return self.form_refused(view::locker_failure(&error)),
        };
        let drive = session.drive.clone();
        spawn(
            async move { (drive.create_locker(&parent, &name, &keyfile).await, key) },
            |drive: &mut DriveState, (created, key): (google_drive::Result<File>, LockerKey)| {
                match created {
                    Ok(_) => {
                        drive.form = None;
                        drive.formed.changed();
                        drive.keep_key(&key);
                        drive.adopt(key);
                        drive.refresh();
                    }
                    Err(error) => drive.form_refused(view::failure(&error)),
                }
            },
        );
    }

    fn keyfile_renewing(
        &mut self,
        (fetched, current, passphrase): (google_drive::Result<Keyfiles>, Passphrase, Passphrase),
    ) {
        let keyfiles = match fetched {
            Ok(keyfiles) => keyfiles,
            Err(error) => return self.form_refused(view::failure(&error)),
        };
        spawn_blocking(
            move || {
                let renewed = opened(&keyfiles, &current)
                    .and_then(|key| keyfiles[0].1.rewrap(&key, &passphrase));
                let files = keyfiles.into_iter().map(|(file, _)| file).collect();
                (renewed, files)
            },
            DriveState::keyfile_renewed,
        );
    }

    fn keyfile_renewed(&mut self, (renewed, files): (google_locker::Result<Keyfile>, Vec<File>)) {
        let Some(session) = &self.session else {
            return;
        };
        let renewed = match renewed {
            Ok(renewed) => renewed,
            Err(error) => return self.form_refused(view::locker_failure(&error)),
        };
        let drive = session.drive.clone();
        spawn(
            async move { drive.replace_keyfiles(&files, &renewed).await },
            |drive: &mut DriveState, replaced: google_drive::Result<usize>| match replaced {
                Ok(kept) => {
                    drive.form = None;
                    drive.formed.changed();
                    let text = match kept {
                        0 => tr!("google.drive.locker.renewed"),
                        kept => tr!("google.drive.locker.renewed-partly", count = kept),
                    };
                    drive.inform(text.to_string());
                }
                Err(error) => drive.form_refused(view::failure(&error)),
            },
        );
    }

    fn form_refused(&mut self, refusal: String) {
        if let Some(form) = self.form.as_mut() {
            form.busy = false;
            form.refusal = Some(refusal);
            self.formed.changed();
        }
    }

    fn drop_lost_thumbnails(&mut self) {
        let mut thumbnails = self.thumbnails.borrow_mut();
        let lost: Vec<String> = thumbnails
            .iter()
            .filter(|(_, thumbnail)| !thumbnail.path.exists())
            .map(|(id, _)| id.clone())
            .collect();
        for id in lost {
            thumbnails.remove(&id);
            self.wanted.remove(&id);
        }
        drop(thumbnails);
        self.drawing.repaint();
    }
}

fn opened(keyfiles: &Keyfiles, passphrase: &str) -> google_locker::Result<LockerKey> {
    let mut failure = None;
    for (_, keyfile) in keyfiles {
        match keyfile.unlock(passphrase) {
            Ok(key) => return Ok(key),
            Err(error) if failure.is_none() || matches!(error, google_locker::Error::Refused) => {
                failure = Some(error);
            }
            Err(_) => {}
        }
    }
    Err(failure.unwrap_or(google_locker::Error::Refused))
}
