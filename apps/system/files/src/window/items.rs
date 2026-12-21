use files_convert::Target;
use rikka_app::prelude::*;
use rikka_ui::Command as Standard;

use crate::browsing::items::{self, Creating};
use crate::browsing::{Commands, Menu, Rows};
use crate::devices::Command;
use crate::media::Start;
use crate::places::Device;
use crate::services::ViewOption;
use crate::window::WindowState;
use crate::wording;

impl WindowState {
    pub(crate) fn menu_items(&self, menu: Menu) -> Vec<MenuItem> {
        let mut rows = Rows::default();
        match menu {
            Menu::Context { .. } if self.tabs.active().chosen_count() > 0 => {
                self.selection_items(&mut rows);
            }
            Menu::Context { pastable, .. } => self.folder_items(&mut rows, pastable),
            Menu::Places { index, .. } => self.places_items(&mut rows, index),
        }
        rows.finish()
    }

    pub(crate) fn tool_menu_items(&self) -> Vec<MenuItem> {
        let mut rows = Rows::default();
        self.tool_items(&mut rows);
        rows.finish()
    }

    pub(crate) fn sort_menu_items(&self) -> Vec<MenuItem> {
        let mut rows = Rows::default();
        items::sorting(self, &mut rows);
        rows.finish()
    }

    fn selection_items(&self, rows: &mut Rows) {
        let tab = self.tabs.active();

        rows.command(
            tr!("files.menu.open"),
            MaterialSymbol::OPEN_IN_NEW,
            WindowState::open_selected,
        );
        if tab.any_folder_selected() {
            rows.command(
                tr!("files.menu.open-tab"),
                MaterialSymbol::TAB,
                WindowState::open_selected_tabs,
            );
        }
        items::open_with(self, rows);
        if tab.at().is_local() && tab.chosen_count() == 1 && tab.any_folder_selected() {
            rows.command(
                tr!("files.menu.terminal"),
                MaterialSymbol::TERMINAL,
                WindowState::open_terminal_in_selection,
            );
        }
        if self.wallpaper_source().is_some() {
            rows.command(
                tr!("files.menu.wallpaper"),
                MaterialSymbol::WALLPAPER,
                WindowState::set_wallpaper,
            );
        }
        self.image_items(rows);
        rows.rule();
        if self.archive_selected().is_some() {
            rows.command(
                tr!("files.menu.extract"),
                MaterialSymbol::UNARCHIVE,
                WindowState::extract,
            );
        }
        if self.packable() {
            rows.command(
                tr!("files.menu.compress"),
                MaterialSymbol::ARCHIVE,
                WindowState::show_compress,
            );
        }
        if self.video_compressible() {
            rows.command(
                tr!("files.menu.compress-video"),
                MaterialSymbol::COMPRESS,
                WindowState::show_video_compression,
            );
        }
        let conversions = self.conversions();
        if !conversions.is_empty() {
            rows.branch(
                tr!("files.menu.convert"),
                MaterialSymbol::CHANGE_CIRCLE,
                conversion_rows(&conversions),
            );
        }
        rows.rule();
        if tab.selection_allows().restore {
            rows.command(
                tr!("files.menu.restore"),
                MaterialSymbol::RESTORE_FROM_TRASH,
                WindowState::restore,
            );
            rows.rule();
        }
        items::editing(self, rows);
        items::creation(self, rows, Creating::Anything);
        items::removal(self, rows);
        items::pin_selection(self, rows);
        items::properties::<WindowState>(rows);
    }

    fn folder_items(&self, rows: &mut Rows, pastable: bool) {
        let tab = self.tabs.active();
        let allows = tab.folder_allows();

        items::creation(self, rows, Creating::Anything);
        items::paste(self, rows, pastable);
        items::reversal(self, rows);
        if allows.empty && !tab.rows().is_empty() {
            rows.command(
                tr!("files.menu.empty-trash"),
                MaterialSymbol::DELETE_FOREVER,
                WindowState::empty_trash,
            );
            rows.rule();
        }
        items::arrangement(self, rows);
        if tab.at().is_local() {
            rows.command(
                tr!("files.menu.terminal"),
                MaterialSymbol::TERMINAL,
                WindowState::open_terminal_here,
            );
        }
        items::here(self, rows);
        rows.rule();
        rows.keyed(
            tr!("files.menu.select-all"),
            MaterialSymbol::CHECK,
            Standard::SelectAll.chord().to_string(),
            WindowState::select_all,
        );
        rows.keyed(
            tr!("files.menu.refresh"),
            MaterialSymbol::REFRESH,
            Standard::Refresh.chord().to_string(),
            WindowState::refresh_active,
        );
    }

    fn tool_items(&self, rows: &mut Rows) {
        rows.keyed(
            tr!("files.menu.new-tab"),
            MaterialSymbol::TAB,
            Standard::NewTab.chord().to_string(),
            WindowState::new_tab,
        );
        rows.rule();
        items::reversal(self, rows);
        items::creation(self, rows, Creating::Folders);
        rows.toggle(
            tr!("files.menu.hidden"),
            MaterialSymbol::VISIBILITY,
            self.services.is_on(ViewOption::Hidden),
            WindowState::toggle_hidden,
        );
        rows.toggle(
            tr!("files.menu.search-contents"),
            MaterialSymbol::SEARCH,
            self.services.is_on(ViewOption::SearchContents),
            WindowState::toggle_search_contents,
        );
        rows.rule();
        items::pin_here(self, rows);
    }

    fn places_items(&self, rows: &mut Rows, index: usize) {
        let Some(row) = self.services.row(index) else {
            return;
        };

        if row.at.is_some() {
            rows.command(
                tr!("files.menu.open"),
                MaterialSymbol::OPEN_IN_NEW,
                move |window: &mut WindowState| window.open_place(index, false),
            );
            rows.command(
                tr!("files.menu.open-tab"),
                MaterialSymbol::TAB,
                move |window: &mut WindowState| window.open_place(index, true),
            );
        }

        if let Some(device) = row.device() {
            rows.rule();
            if device.actions.unlock {
                rows.command(
                    tr!("files.menu.unlock"),
                    MaterialSymbol::LOCK_OPEN,
                    move |window: &mut WindowState| window.open_place(index, false),
                );
            }
            items::device_commands(rows, device);
            if !row.busy {
                self.disk_items(rows, device);
            }
            return;
        }

        let pinned = row.is_pin();
        let Some(at) = row.at else {
            return;
        };
        rows.rule();
        items::place_pin::<WindowState>(rows, at, pinned);
    }

    fn disk_items(&self, rows: &mut Rows, device: &Device) {
        rows.rule();
        if device.actions.format {
            let id = device.id.clone();
            rows.command(
                tr!("files.menu.format"),
                MaterialSymbol::CLEANING_SERVICES,
                move |window: &mut WindowState| window.show_volume_format(&id),
            );
        }
        let Some(disk) = device.disk.clone().filter(|_| device.actions.whole_disk) else {
            return;
        };
        let whole = disk.clone();
        rows.command(
            match device.actions.format {
                true => tr!("files.menu.format-disk"),
                false => tr!("files.menu.format"),
            },
            MaterialSymbol::CLEANING_SERVICES,
            move |window: &mut WindowState| window.show_disk_format(&whole),
        );
        let target = disk.clone();
        rows.command(
            tr!("files.menu.write-image"),
            MaterialSymbol::USB,
            move |window: &mut WindowState| {
                window.open_media(Start::Write {
                    image: None,
                    disk: Some(target.clone()),
                });
            },
        );
        rows.command(
            tr!("files.menu.backup-disk"),
            MaterialSymbol::BACKUP,
            move |window: &mut WindowState| {
                window.open_media(Start::Backup {
                    disk: Some(disk.clone()),
                });
            },
        );
    }

    fn image_items(&self, rows: &mut Rows) {
        let Some(path) = self.image_selected() else {
            return;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if name.as_deref().is_some_and(files_media::is_disc_image) {
            let mounted = path.clone();
            items::device_command(
                rows,
                tr!("files.menu.mount-image"),
                MaterialSymbol::ALBUM,
                Command::MountImage(mounted),
            );
        }
        rows.command(
            tr!("files.menu.write-to-drive"),
            MaterialSymbol::USB,
            move |window: &mut WindowState| {
                window.open_media(Start::Write {
                    image: Some(path.clone()),
                    disk: None,
                });
            },
        );
    }
}

fn conversion_rows(targets: &[Target]) -> Rows {
    let mut formats = Rows::default();
    let mut shrinks = Rows::default();
    let mut extracts = Rows::default();
    let mut strips = false;
    for &target in targets {
        let rows = match target {
            Target::StripMetadata => {
                strips = true;
                continue;
            }
            Target::Shrink(_) => &mut shrinks,
            Target::Extract(_) => &mut extracts,
            _ => &mut formats,
        };
        rows.item(
            wording::conversion(target),
            move |window: &mut WindowState| window.convert_to(target),
        );
    }
    formats.rule();
    formats.branch(
        tr!("files.convert.shrink"),
        MaterialSymbol::PHOTO_SIZE_SELECT_LARGE,
        shrinks,
    );
    formats.branch(
        tr!("files.convert.extract"),
        MaterialSymbol::MUSIC_NOTE,
        extracts,
    );
    if strips {
        formats.command(
            tr!("files.convert.strip"),
            MaterialSymbol::LOCATION_OFF,
            |window: &mut WindowState| window.convert_to(Target::StripMetadata),
        );
    }
    formats.rule();
    formats.command(
        tr!("files.convert.more"),
        MaterialSymbol::TUNE,
        WindowState::show_convert,
    );
    formats
}
