mod button;
mod notice;
mod panel;

pub(crate) use button::{BUTTON, button};
pub(crate) use panel::{panel, row as item_row};

use std::path::Path;

use browser_model::{
    DownloadItem, DownloadKey, ProfileId, ProfileKey, ProgressUpdate, StoredDownload, TabId,
};
use browser_store::{Download, NewDownload};
use rikka_app::prelude::*;
use rikka_web::DownloadCommand;

use crate::shell::Shell;

const KEPT: usize = 200;

impl Shell {
    pub(crate) fn download_changed(&mut self, profile: ProfileId, download: &rikka_web::Download) {
        self.know_download(profile, download);
        let followed = self
            .browser()
            .page_services()
            .downloads_mut()
            .follow(download);
        let Some(ProgressUpdate {
            item,
            stored,
            finished,
        }) = followed
        else {
            return;
        };
        self.store_download(stored);
        if finished {
            self.download_finished(item);
        }
    }

    pub(crate) fn downloads_interrupted(&mut self, profile: ProfileId) {
        let interrupted = self
            .browser()
            .page_services()
            .downloads_mut()
            .interrupt(profile);
        for stored in interrupted {
            self.store_download(Some(stored));
        }
    }

    fn know_download(&mut self, profile: ProfileId, download: &rikka_web::Download) {
        let page_services = self.browser().page_services();
        if page_services.downloads().knows(&download.id) {
            return;
        }
        let (key, stored) = match download.private {
            true => (ProfileKey::Private, None),
            false => {
                let record = NewDownload {
                    url: download.uri.clone(),
                    path: download.path.clone().unwrap_or_default(),
                    mime: download.mime_type.clone(),
                    total: download.total,
                };
                let stored = self.browser().store().record_download(profile, record);
                (ProfileKey::Persistent(profile), Some(stored))
            }
        };
        page_services.downloads_mut().begin(key, download, stored);
        let tab = download
            .session
            .as_ref()
            .and_then(|session| self.browser().tab_showing(session));
        if let Some(tab) = tab {
            self.reveal_download(tab);
        }
    }

    fn store_download(&mut self, stored: Option<StoredDownload>) {
        let Some(StoredDownload { id, progress, path }) = stored else {
            return;
        };
        let store = self.browser().store();
        if let Some(path) = path {
            store.set_download_path(id, path);
        }
        store.update_download(id, progress);
    }

    fn reveal_download(&mut self, tab: TabId) {
        let window = self.model().windows.window_of(tab).unwrap_or(self.id());
        if window == self.id() {
            self.show_downloads();
        } else if let Some(sender) = self.browser().sender(window) {
            let _ = sender.send(|shell: &mut Shell| shell.show_downloads());
        }
    }

    pub(crate) fn load_downloads(&mut self) {
        let Some(profile) = self.persistent_profile() else {
            return;
        };
        if !self
            .browser()
            .page_services()
            .downloads_mut()
            .needs_loading(profile)
        {
            return;
        }
        let store = self.browser().store();
        spawn_blocking(
            move || {
                store.flush()?;
                store.downloads(profile, KEPT)
            },
            |shell: &mut Shell, stored: browser_store::Result<Vec<Download>>| match stored {
                Ok(stored) => shell
                    .browser()
                    .page_services()
                    .downloads_mut()
                    .merge(stored),
                Err(error) => tracing::warn!(%error, "failed to read download history"),
            },
        );
    }

    fn download_item(&self, item: DownloadKey) -> Option<DownloadItem> {
        self.browser()
            .page_services()
            .downloads()
            .item(item)
            .cloned()
    }

    pub(crate) fn open_download(&mut self, item: DownloadKey) {
        if let Some(path) = self.download_item(item).and_then(|item| item.path) {
            open_path(&path);
        }
    }

    pub(crate) fn show_download_folder(&mut self, item: DownloadKey) {
        let folder = self
            .download_item(item)
            .and_then(|item| Some(item.path?.parent()?.to_owned()));
        if let Some(folder) = folder {
            open_path(&folder);
        }
    }

    fn command_engine(&self, item: &DownloadItem, command: DownloadCommand) {
        if let (Some(web), Some(runtime)) = (&item.web, self.browser().running_engine(item.profile))
        {
            runtime.command_download(web.clone(), command);
        }
    }

    pub(crate) fn command_download(&mut self, item: DownloadKey, command: DownloadCommand) {
        if let Some(download) = self.download_item(item) {
            self.command_engine(&download, command);
        }
    }

    pub(crate) fn forget_download(&mut self, item: DownloadKey) {
        let removed = self.browser().page_services().downloads_mut().remove(item);
        let Some(removed) = removed else {
            return;
        };
        self.command_engine(&removed, DownloadCommand::Remove);
        if let DownloadKey::StoredDownload(id) = removed.key {
            self.browser().store().remove_download(id);
        }
    }

    pub(crate) fn clear_downloads(&mut self) {
        let key = self.model().profile_here(self.id());
        let ended = self
            .browser()
            .page_services()
            .downloads_mut()
            .clear_ended(key);
        for item in &ended {
            self.command_engine(item, DownloadCommand::Remove);
        }
        if let ProfileKey::Persistent(profile) = key {
            self.browser().store().clear_finished_downloads(profile);
        }
    }
}

fn open_path(path: &Path) {
    if let Err(error) = rikka_open::open(&path.to_string_lossy()) {
        tracing::warn!(%error, path = %path.display(), "failed to open download");
    }
}
