use std::path::PathBuf;

use rikka_app::prelude::*;

use crate::devices::Command;
use crate::media::{self, Start};
use crate::window::WindowState;

impl WindowState {
    pub(super) fn image_selected(&self) -> Option<PathBuf> {
        let row = self.tabs.active().only_selected()?;
        if row.is_directory() || !files_media::is_image(&row.name) {
            return None;
        }
        row.at.to_path()
    }

    pub(super) fn disc_image(&self, index: usize) -> Option<PathBuf> {
        let row = self.tabs.active().rows().get(index)?;
        if row.is_directory() || !files_media::is_disc_image(&row.name) {
            return None;
        }
        row.at.to_path()
    }

    pub(super) fn mount_image(&mut self, path: PathBuf) {
        self.devices.run(Command::MountImage(path));
    }

    pub(crate) fn open_media(&mut self, start: Start) {
        open_window(media::window(start));
    }
}
