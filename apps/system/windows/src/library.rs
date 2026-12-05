use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use jiff::Timestamp;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter as FileFilter};
use rikka_ui::{Accept, DragAction, DragOffer, hash_of};
use rikka_widgets::{column, row};
use windows_library::{App, AppId, Kind, Target};
use windows_prefix::PrefixId;

use crate::first_run;
use crate::format;
use crate::load::loading_with;
use crate::manager::{Confirm, Manager, Page};
use crate::services::{failed, open_path};
use crate::sessions::Activity;
use crate::widgets::{labelled, picture, stat};

const CARD: f32 = 236.0;
const ICON: f32 = 56.0;
const URI_LIST: &str = "text/uri-list";
const PROGRAM_PATTERNS: [&str; 6] = ["*.exe", "*.EXE", "*.msi", "*.MSI", "*.lnk", "*.LNK"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Sort {
    #[default]
    Name,
    LastPlayed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Shown {
    #[default]
    All,
    Games,
    Applications,
}

const SORTS: [Sort; 2] = [Sort::Name, Sort::LastPlayed];
const SHOWN: [Shown; 3] = [Shown::All, Shown::Games, Shown::Applications];

pub(crate) struct LibraryView {
    query: TextDocument,
    sort: Sort,
    shown: Shown,
    errors: std::collections::HashMap<AppId, String>,
}

impl Default for LibraryView {
    fn default() -> LibraryView {
        LibraryView {
            query: TextDocument::new(""),
            sort: Sort::default(),
            shown: Shown::default(),
            errors: std::collections::HashMap::new(),
        }
    }
}

impl std::fmt::Debug for LibraryView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LibraryView")
            .field("sort", &self.sort)
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    id: AppId,
    name: String,
    kind: Kind,
    icon: Option<PathBuf>,
    play_time: Duration,
    last_played: Option<Timestamp>,
    activity: Activity,
    failure: Option<String>,
}

impl Manager {
    pub(crate) fn choose_program(&mut self) {
        let chooser = Chooser::open(tr!("windows.add.choose-title").to_string())
            .parent(window_identifier())
            .filter(
                PROGRAM_PATTERNS.iter().fold(
                    FileFilter::named(tr!("windows.add.filter").to_string())
                        .mime_type("application/x-ms-dos-executable")
                        .mime_type("application/x-msdownload")
                        .mime_type("application/x-msi")
                        .mime_type("application/x-ms-shortcut"),
                    |filter, pattern| filter.pattern(*pattern),
                ),
            );
        spawn_blocking(
            move || chooser.run().map_err(failed),
            |manager: &mut Manager, picked: Result<ChooserResponse, String>| match picked {
                Ok(ChooserResponse::Files(files)) => {
                    if let Some(file) = files.into_iter().next() {
                        manager.begin_adding(file);
                    }
                }
                Ok(ChooserResponse::Cancelled) => {}
                Err(error) => manager.notice = Some(error),
            },
        );
    }

    fn dropped(offer: DragOffer) {
        spawn_blocking(
            move || {
                offer
                    .uris()
                    .iter()
                    .find_map(|uri| rikka_open::uri_to_path(uri))
            },
            |manager: &mut Manager, path: Option<PathBuf>| {
                if let Some(path) = path {
                    manager.begin_adding(path);
                }
            },
        );
    }

    fn set_sort(&mut self, at: usize) {
        if let Some(sort) = SORTS.get(at) {
            self.library.sort = *sort;
        }
    }

    fn set_shown(&mut self, at: usize) {
        if let Some(shown) = SHOWN.get(at) {
            self.library.shown = *shown;
        }
    }

    pub(crate) fn open_app_folder(&mut self, id: AppId) {
        let Some(app) = self.app(&id).cloned() else {
            return;
        };
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || {
                let prefix = services.prefixes.get(&app.prefix).map_err(failed)?;
                let folder = app
                    .target
                    .host_path(&prefix)
                    .and_then(|path| path.parent().map(PathBuf::from))
                    .unwrap_or_else(|| prefix.drive_c());
                open_path(&folder)
            },
            move |manager: &mut Manager, opened: Result<(), String>| {
                if let Err(error) = opened {
                    manager.library.errors.insert(id.clone(), error);
                }
            },
        );
    }

    pub(crate) fn ask_remove_app(&mut self, id: AppId) {
        let Some(app) = self.app(&id) else {
            return;
        };
        let prefix_shared = self.apps.ready().is_some_and(|apps| {
            apps.iter()
                .any(|other| other.id != id && other.prefix == app.prefix)
        });
        let confirm = Confirm::RemoveApp {
            name: app.name.clone(),
            prefix: app.prefix.clone(),
            with_prefix: false,
            prefix_shared,
            app: id,
        };
        self.ask(confirm);
    }

    pub(crate) fn remove_app(&mut self, id: AppId, with_prefix: bool) {
        if self.sessions.activity(&id) != Activity::Idle {
            self.library
                .errors
                .insert(id, tr!("windows.library.remove-running").to_string());
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || -> Result<(AppId, Option<PrefixId>), String> {
                let removed = services.library.remove(&id).map_err(failed)?;
                services.icons.remove(&id).map_err(failed)?;
                services.entries.remove(&id).map_err(failed)?;
                let mut deleted = None;
                if with_prefix
                    && services
                        .library
                        .using_prefix(&removed.prefix)
                        .map_err(failed)?
                        .is_empty()
                {
                    services.prefixes.delete(&removed.prefix).map_err(failed)?;
                    deleted = Some(removed.prefix);
                }
                Ok((id, deleted))
            },
            |manager: &mut Manager, removed: Result<(AppId, Option<PrefixId>), String>| {
                match removed {
                    Ok((id, deleted)) => {
                        if let Some(apps) = manager.apps.ready_mut() {
                            apps.retain(|app| app.id != id);
                        }
                        if manager
                            .details
                            .as_ref()
                            .is_some_and(|details| details.app == id)
                        {
                            manager.go(Page::Library);
                        }
                        if deleted.is_some() {
                            manager.reload_prefixes();
                        }
                    }
                    Err(error) => manager.notice = Some(error),
                }
            },
        );
    }

    fn tiles(&self, apps: &[App]) -> Vec<Tile> {
        let query = self.library.query.text().trim().to_lowercase();
        let mut tiles: Vec<Tile> = apps
            .iter()
            .filter(|app| match self.library.shown {
                Shown::All => true,
                Shown::Games => app.kind == Kind::Game,
                Shown::Applications => app.kind == Kind::Application,
            })
            .filter(|app| query.is_empty() || app.name.to_lowercase().contains(&query))
            .map(|app| Tile {
                id: app.id.clone(),
                name: app.name.clone(),
                kind: app.kind,
                icon: app.icon.clone(),
                play_time: app.play_time,
                last_played: app.last_played,
                activity: self.sessions.activity(&app.id),
                failure: self
                    .sessions
                    .failures
                    .get(&app.id)
                    .or_else(|| self.library.errors.get(&app.id))
                    .cloned(),
            })
            .collect();
        match self.library.sort {
            Sort::Name => tiles.sort_by_key(|tile| tile.name.to_lowercase()),
            Sort::LastPlayed => tiles.sort_by(|left, right| {
                right
                    .last_played
                    .cmp(&left.last_played)
                    .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            }),
        }
        tiles
    }
}

fn sort_label(sort: Sort) -> Label {
    match sort {
        Sort::Name => tr!("windows.library.sort-name"),
        Sort::LastPlayed => tr!("windows.library.sort-played"),
    }
}

fn shown_label(shown: Shown) -> Label {
    match shown {
        Shown::All => tr!("windows.library.all"),
        Shown::Games => tr!("windows.library.games"),
        Shown::Applications => tr!("windows.library.applications"),
    }
}

pub(crate) fn view(manager: &Manager) -> Element {
    let header = row! {
        column! {
            text(tr!("windows.library.title")).title().bold();
            text(tr!("windows.library.subtitle")).caption().muted();
        }
        .gap(Space::HAIR)
        .grow(1.0);
        button(labelled(MaterialSymbol::ADD, tr!("windows.library.add")))
            .primary()
            .on_press(Manager::choose_program);
    }
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::NORMAL,
        Space::WIDE,
    ))
    .fill_width();
    let controls = toolbar()
        .flexible(
            search_field(&manager.library.query)
                .placeholder(tr!("windows.library.search"))
                .on_change(|| {})
                .fill_width(),
            200.0,
        )
        .group(tool_group([tool_item(
            segmented(
                SHOWN
                    .iter()
                    .position(|shown| *shown == manager.library.shown)
                    .unwrap_or_default(),
            )
            .segments(SHOWN.map(shown_label))
            .on_select(Manager::set_shown)
            .width(Length::px(300.0)),
        )
        .overflow([menu_item(tr!("windows.library.show")).choices(
            SHOWN.map(shown_label),
            SHOWN
                .iter()
                .position(|shown| *shown == manager.library.shown),
            Manager::set_shown,
        )])]))
        .group(tool_group([tool_item(
            segmented(
                SORTS
                    .iter()
                    .position(|sort| *sort == manager.library.sort)
                    .unwrap_or_default(),
            )
            .segments(SORTS.map(sort_label))
            .on_select(Manager::set_sort)
            .width(Length::px(220.0)),
        )
        .overflow([menu_item(tr!("windows.library.sort")).choices(
            SORTS.map(sort_label),
            SORTS.iter().position(|sort| *sort == manager.library.sort),
            Manager::set_sort,
        )])]))
        .padding(Inset::xy(Space::WIDE, Space::NONE))
        .fill_width();
    let first_run = manager.needs_first_run().then(|| {
        motion::unfold(
            "first-run",
            container(first_run::card(manager))
                .padding(Inset::edges(
                    Space::NONE,
                    Space::WIDE,
                    Space::NORMAL,
                    Space::WIDE,
                ))
                .fill_width(),
        )
    });
    let ordering = (
        manager.library.query.text().to_owned(),
        manager.library.sort,
        manager.library.shown,
    );
    let body = loading_with(&manager.apps, |apps| {
        let tiles: Rc<[Tile]> = manager.tiles(apps).into();
        let state = match (apps.is_empty(), tiles.is_empty()) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        let content = match state {
            0 => status_page(MaterialSymbol::SPORTS_ESPORTS, tr!("windows.library.empty"))
                .action(
                    button(labelled(MaterialSymbol::ADD, tr!("windows.library.add")))
                        .primary()
                        .on_press(Manager::choose_program),
                )
                .grow(1.0)
                .fill_width()
                .any(),
            1 => status_page(MaterialSymbol::SEARCH_OFF, tr!("windows.library.no-match"))
                .grow(1.0)
                .fill_width()
                .any(),
            _ => {
                let named = Rc::clone(&tiles);
                lazy_tiles(Length::px(CARD), tiles.len(), move |slot| {
                    tile(&tiles[slot.index])
                })
                .named(move |at| hash_of(&named[at].id))
                .orders_by(ordering.clone())
                .rearrange(Rearrange::Glide)
                .gap(Space::ROOMY)
                .padding(Inset::edges(
                    Space::NORMAL,
                    Space::WIDE,
                    Space::WIDE,
                    Space::WIDE,
                ))
                .grow(1.0)
                .fill_width()
                .any()
            }
        };
        (state, content)
    });
    drop_zone(
        column! {
            header;
            first_run;
            controls;
            container(body).grow(1.0).fill_width();
        }
        .gap(Space::SNUG)
        .fill(),
    )
    .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
    .on_drop(|offer: DragOffer, _: DragAction| Manager::dropped(offer))
    .fill()
    .any()
}

fn tile(tile: &Tile) -> Element {
    let opened = tile.id.clone();
    let played = tile.id.clone();
    let stopped = tile.id.clone();
    let menued = tile.id.clone();
    let action = match tile.activity {
        Activity::Idle => button(labelled(
            MaterialSymbol::PLAY_ARROW,
            tr!("windows.action.play"),
        ))
        .primary()
        .on_press(move |manager: &mut Manager| manager.play(played.clone()))
        .grow(1.0)
        .any(),
        Activity::Starting => button(labelled(
            MaterialSymbol::PLAY_ARROW,
            tr!("windows.run.starting"),
        ))
        .primary()
        .loading(true)
        .grow(1.0)
        .any(),
        Activity::Running => button(labelled(MaterialSymbol::STOP, tr!("windows.action.stop")))
            .danger()
            .on_press(move |manager: &mut Manager| manager.stop(&stopped))
            .grow(1.0)
            .any(),
        Activity::Stopping => button(labelled(MaterialSymbol::STOP, tr!("windows.run.stopping")))
            .danger()
            .loading(true)
            .grow(1.0)
            .any(),
    };
    let (played_label, _) = format::play_time(tile.play_time);
    let (last_label, _) = format::last_played(tile.last_played);
    hover_lift(
        container(
            column! {
                row! {
                    picture(tile.icon.as_deref(), tile.kind, ICON, 14.0);
                    column! {
                        text(tile.name.clone()).label().semibold().no_wrap().fill_width();
                        row! {
                            match tile.activity {
                                Activity::Running | Activity::Stopping => badge(tr!("windows.run.running")).tint(palette().success),
                                Activity::Starting => badge(tr!("windows.run.starting")).tint(palette().accent),
                                Activity::Idle => match tile.kind {
                                    Kind::Game => badge(tr!("windows.kind.game")).tint(palette().text_muted),
                                    Kind::Application => badge(tr!("windows.kind.application")).tint(palette().text_muted),
                                },
                            };
                        };
                    }
                    .gap(Space::TIGHT)
                    .grow(1.0)
                    .min_width(0.0);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center)
                .fill_width();
                row! {
                    if !tile.play_time.is_zero() {
                        stat(MaterialSymbol::SCHEDULE, played_label);
                    }
                    stat(MaterialSymbol::HISTORY, last_label);
                }
                .gap(Space::NORMAL)
                .fill_width();
                tile.failure.as_ref().map(|failure| {
                    text(failure.clone()).caption().color(palette().danger).no_wrap().fill_width()
                });
                row! {
                    action;
                    menu_button(
                        icon(MaterialSymbol::MORE_VERT).extent(Length::px(18.0)),
                        move |_: &mut Manager| tile_menu(&menued),
                    )
                    .ghost()
                    .icon_only()
                    .align_end();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
            }
            .gap(Space::NORMAL)
            .fill_width(),
        )
        .padding(Inset::all(Space::ROOMY))
        .surface()
        .radius(Corner::Panel)
        .border(1.0, palette().outline)
        .on_press(move |manager: &mut Manager| manager.open_details(opened.clone()))
        .fill_width(),
    )
    .width(Length::px(CARD))
    .any()
}

fn tile_menu(id: &AppId) -> Vec<MenuItem> {
    let details = id.clone();
    let folder = id.clone();
    let removed = id.clone();
    vec![
        menu_item(tr!("windows.library.details"))
            .icon(MaterialSymbol::INFO)
            .on_press(move |manager: &mut Manager| manager.open_details(details.clone())),
        menu_item(tr!("windows.library.open-folder"))
            .icon(MaterialSymbol::FOLDER_OPEN)
            .on_press(move |manager: &mut Manager| manager.open_app_folder(folder.clone())),
        menu_separator(),
        menu_item(tr!("windows.action.remove"))
            .icon(MaterialSymbol::DELETE)
            .on_press(move |manager: &mut Manager| manager.ask_remove_app(removed.clone())),
    ]
}

pub(crate) fn target_label(target: &Target) -> String {
    match target {
        Target::Prefix { windows_path } => windows_path.clone(),
        Target::Host { path } => path.display().to_string(),
    }
}
