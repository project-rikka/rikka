use std::path::PathBuf;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_ui::Element;
use rikka_widgets::{column, row};
use wine_bottles::{Bottle, program_name};

use crate::run::Invocation;
use crate::wine::{Page, STAGE, Wine};

const SHEET: f32 = 460.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Run,
    Add,
}

pub(crate) struct Opening {
    path: PathBuf,
    bottle: Option<String>,
    keep: bool,
    purpose: Purpose,
}

impl Wine {
    pub(crate) fn begin_opening(&mut self, path: PathBuf) {
        self.open_chosen(path, Purpose::Run);
    }

    fn open_chosen(&mut self, path: PathBuf, purpose: Purpose) {
        let bottle = match self.page {
            Page::Bottle => self.selected.clone(),
            _ => None,
        }
        .or_else(|| self.bottles.first().map(|bottle| bottle.id.clone()));
        self.opening = Some(Opening {
            path,
            bottle,
            keep: purpose == Purpose::Add,
            purpose,
        });
    }

    pub(crate) fn choose_file_to_run(&mut self) {
        self.choose(Purpose::Run);
    }

    pub(crate) fn choose_program_to_add(&mut self) {
        self.choose(Purpose::Add);
    }

    fn choose(&mut self, purpose: Purpose) {
        let chooser =
            Chooser::open(tr!("wine.opening.choose").to_string()).parent(window_identifier());
        spawn_blocking(
            move || chooser.run().map_err(|error| error.to_string()),
            move |wine: &mut Wine, picked: Result<ChooserResponse, String>| match picked {
                Ok(ChooserResponse::Files(files)) => {
                    if let Some(file) = files.into_iter().next() {
                        wine.open_chosen(file, purpose);
                    }
                }
                Ok(ChooserResponse::Cancelled) => {}
                Err(error) => wine.fail(error),
            },
        );
    }

    fn cancel_opening(&mut self) {
        self.opening = None;
    }

    fn pick_opening_bottle(&mut self, at: usize) {
        let id = self.bottles.get(at).map(|bottle| bottle.id.clone());
        if let Some(opening) = &mut self.opening {
            opening.bottle = id;
        }
    }

    fn set_keep(&mut self, keep: bool) {
        if let Some(opening) = &mut self.opening {
            opening.keep = keep;
        }
    }

    fn accept_opening(&mut self) {
        let Some(opening) = self.opening.take() else {
            return;
        };
        let Some(id) = opening.bottle else {
            return;
        };
        if !opening.keep {
            self.launch(
                &id,
                Invocation::Executable {
                    path: opening.path,
                    arguments: Vec::new(),
                },
            );
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let Some(bottle) = self.bottle(&id).cloned() else {
            return;
        };
        let run = opening.purpose == Purpose::Run;
        let path = opening.path;
        spawn_blocking(
            move || {
                let name = program_name(&path);
                let executable = bottle.windows_path(&path);
                let mut added = String::new();
                let updated = services.bottles.update(&bottle.id, |config| {
                    added = config.add_program(&name, executable, String::new());
                })?;
                if let Err(error) =
                    updated.save_icon(&added, &path, wine_bottles::IconChoice::Index(0))
                {
                    tracing::debug!("{error}");
                }
                Ok((updated, added))
            },
            move |wine: &mut Wine, added: wine_bottles::Result<(Bottle, String)>| match added {
                Ok((bottle, program)) => {
                    let id = bottle.id.clone();
                    wine.replace_bottle(bottle);
                    wine.open_bottle(id.clone());
                    if run {
                        wine.launch(&id, Invocation::Program(program));
                    }
                }
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }
}

pub(crate) fn sheet(wine: &Wine) -> Vec<Element> {
    let Some(opening) = &wine.opening else {
        return Vec::new();
    };
    let chosen = opening
        .bottle
        .as_deref()
        .and_then(|id| wine.bottles.iter().position(|bottle| bottle.id == id));
    let name = opening
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let has_bottles = !wine.bottles.is_empty();
    let action = match opening.purpose {
        Purpose::Run => labelled(MaterialSymbol::PLAY_ARROW, tr!("wine.action.run")).any(),
        Purpose::Add => labelled(MaterialSymbol::ADD, tr!("wine.action.add")).any(),
    };
    rikka_widgets::sheet(
        column! {
            text(match opening.purpose {
                Purpose::Run => tr!("wine.opening.run-title"),
                Purpose::Add => tr!("wine.opening.add-title"),
            })
            .label()
            .semibold();
            row! {
                icon(MaterialSymbol::DESCRIPTION).extent(Length::px(20.0)).color(palette().accent);
                text(name).label().no_wrap().grow(1.0).min_width(0.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            text(tr!("wine.opening.bottle")).label();
            match has_bottles {
                true => combo(chosen)
                    .options(wine.bottles.iter().map(|bottle| bottle.config.name.clone()))
                    .on_select(Wine::pick_opening_bottle)
                    .fill_width()
                    .any(),
                false => row! {
                    text(tr!("wine.opening.no-bottles")).caption().muted().grow(1.0);
                    button(text(tr!("wine.bottles.new"))).secondary().on_press(|wine: &mut Wine| {
                        wine.opening = None;
                        wine.begin_creating();
                    });
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width()
                .any(),
            };
            if opening.purpose == Purpose::Run {
                field(tr!("wine.opening.keep"), switch(opening.keep).on_toggle(Wine::set_keep));
            }
            row! {
                spacer().grow(1.0);
                button(text(tr!("wine.action.cancel"))).ghost().on_press(Wine::cancel_opening);
                button(action)
                    .primary()
                    .enabled(chosen.is_some())
                    .on_press(Wine::accept_opening);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .padding(20.0)
        .fill_width(),
    )
    .width(SHEET)
    .on_dismiss(Wine::cancel_opening)
    .keyed("wine-opening")
    .centered_on(STAGE)
    .with_scrim()
}
