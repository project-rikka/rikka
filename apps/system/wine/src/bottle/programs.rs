use std::path::PathBuf;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::{Element, hash_of};
use rikka_widgets::{column, row};
use wine_bottles::{Bottle, ProgramOrigin};

use crate::format;
use crate::run::{self, Invocation};
use crate::widgets::{labelled, picture, stat};
use crate::wine::Wine;

const CARD: f32 = 240.0;
const ICON: f32 = 48.0;

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    id: String,
    name: String,
    icon: Option<PathBuf>,
    play_seconds: u64,
    last_played: Option<i64>,
    running: bool,
    hidden: bool,
    in_launcher: bool,
    removable: bool,
}

impl Wine {
    fn toggle_hidden_programs(&mut self, shown: bool) {
        self.bottle.show_hidden = shown;
    }

    fn rescan(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(bottle) = self.selected_bottle().cloned() else {
            return;
        };
        spawn_blocking(
            move || {
                run::refresh_programs(&services, &bottle);
                services.bottles.get(&bottle.id)
            },
            |wine: &mut Wine, scanned: wine_bottles::Result<Bottle>| match scanned {
                Ok(bottle) => wine.refresh_bottle(bottle),
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }

    fn play(&mut self, program: String) {
        if let Some(id) = self.selected.clone() {
            self.launch(&id, Invocation::Program(program));
        }
    }

    fn stop_program(&mut self, program: &str) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if let Some(record) = self.program_run(&id, program).cloned() {
            self.stop_runs(vec![record]);
        }
    }

    fn set_in_launcher(&mut self, program: String, shown: bool) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(id) = self.selected.clone() else {
            return;
        };
        spawn_blocking(
            move || {
                let bottle = services.bottles.update(&id, |config| {
                    if let Some(found) = config.program_mut(&program) {
                        found.in_launcher = shown;
                    }
                })?;
                match shown {
                    true => run::write_entry(&services, &bottle, &program),
                    false => services.entries.remove(&id, &program)?,
                }
                Ok(bottle)
            },
            |wine: &mut Wine, updated: wine_bottles::Result<Bottle>| match updated {
                Ok(bottle) => wine.replace_bottle(bottle),
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }

    fn set_program_hidden(&mut self, program: String, hidden: bool) {
        if let Some(id) = self.selected.clone() {
            self.edit_bottle(&id, move |config| {
                if let Some(found) = config.program_mut(&program) {
                    found.hidden = hidden;
                }
            });
        }
    }

    fn remove_program(&mut self, program: String) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(id) = self.selected.clone() else {
            return;
        };
        spawn_blocking(
            move || {
                services.entries.remove(&id, &program)?;
                services.bottles.remove_program(&id, &program)
            },
            |wine: &mut Wine, updated: wine_bottles::Result<Bottle>| match updated {
                Ok(bottle) => wine.replace_bottle(bottle),
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }
}

pub(super) fn view(wine: &Wine, bottle: &Bottle) -> Element {
    let shown_hidden = wine.bottle.show_hidden;
    let tiles: Rc<[Tile]> = bottle
        .config
        .programs
        .iter()
        .filter(|program| shown_hidden || !program.hidden)
        .map(|program| Tile {
            id: program.id.clone(),
            name: program.name.clone(),
            icon: wine
                .bottle
                .files
                .icons
                .contains(&program.id)
                .then(|| bottle.icon(&program.id)),
            play_seconds: program.play_seconds,
            last_played: program.last_played,
            running: wine.program_run(&bottle.id, &program.id).is_some(),
            hidden: program.hidden,
            in_launcher: program.in_launcher,
            removable: program.origin == ProgramOrigin::Added,
        })
        .collect();
    let hidden_count = bottle
        .config
        .programs
        .iter()
        .filter(|program| program.hidden)
        .count();
    let toolbar = row! {
        spacer().grow(1.0);
        if hidden_count > 0 {
            row! {
                text(tr!("wine.programs.show-hidden", count = &hidden_count.to_string())).caption();
                switch(shown_hidden).on_toggle(Wine::toggle_hidden_programs);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        button(labelled(MaterialSymbol::REFRESH, tr!("wine.programs.rescan")))
            .ghost()
            .on_press(Wine::rescan);
        button(labelled(MaterialSymbol::ADD, tr!("wine.programs.add")))
            .secondary()
            .on_press(Wine::choose_program_to_add);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::WIDE, Space::NONE))
    .fill_width();
    let named = Rc::clone(&tiles);
    let body = match tiles.is_empty() {
        true => motion::swap(
            "empty",
            status_page(MaterialSymbol::APPS, tr!("wine.programs.empty"))
                .action(
                    button(labelled(
                        MaterialSymbol::PLAY_ARROW,
                        tr!("wine.programs.run-file"),
                    ))
                    .primary()
                    .on_press(Wine::choose_file_to_run),
                )
                .grow(1.0)
                .fill_width(),
        ),
        false => motion::swap(
            "tiles",
            lazy_tiles(Length::px(CARD), tiles.len(), move |slot| {
                tile(&tiles[slot.index])
            })
            .named(move |at| hash_of(&named[at].id))
            .rearrange(Rearrange::Glide)
            .gap(Space::ROOMY)
            .padding(Inset::edges(
                Space::NONE,
                Space::WIDE,
                Space::WIDE,
                Space::WIDE,
            ))
            .grow(1.0)
            .fill_width(),
        ),
    };
    column! {
        toolbar;
        body;
    }
    .gap(Space::NORMAL)
    .fill()
    .any()
}

fn tile(tile: &Tile) -> Element {
    let played = tile.id.clone();
    let stopped = tile.id.clone();
    let action = match tile.running {
        false => button(labelled(
            MaterialSymbol::PLAY_ARROW,
            tr!("wine.action.play"),
        ))
        .primary()
        .on_press(move |wine: &mut Wine| wine.play(played.clone()))
        .fill_width()
        .any(),
        true => button(labelled(MaterialSymbol::STOP, tr!("wine.action.stop")))
            .danger()
            .on_press(move |wine: &mut Wine| wine.stop_program(&stopped))
            .fill_width()
            .any(),
    };
    let last = match tile.last_played {
        Some(unix) => format::ago(unix),
        None => tr!("wine.time.never"),
    };
    let menu = {
        let program = tile.id.clone();
        let in_launcher = tile.in_launcher;
        let hidden = tile.hidden;
        let removable = tile.removable;
        menu_button(
            icon(MaterialSymbol::MORE_VERT).extent(Length::px(18.0)),
            move |_: &mut Wine| {
                let launcher = program.clone();
                let hide = program.clone();
                let remove = program.clone();
                let mut items = vec![
                    menu_item(match in_launcher {
                        true => tr!("wine.programs.remove-from-launcher"),
                        false => tr!("wine.programs.add-to-launcher"),
                    })
                    .icon(MaterialSymbol::APPS)
                    .on_press(move |wine: &mut Wine| {
                        wine.set_in_launcher(launcher.clone(), !in_launcher)
                    }),
                    menu_item(match hidden {
                        true => tr!("wine.programs.unhide"),
                        false => tr!("wine.programs.hide"),
                    })
                    .icon(MaterialSymbol::VISIBILITY_OFF)
                    .on_press(move |wine: &mut Wine| {
                        wine.set_program_hidden(hide.clone(), !hidden)
                    }),
                ];
                if removable {
                    items.push(
                        menu_item(tr!("wine.action.remove"))
                            .icon(MaterialSymbol::DELETE)
                            .on_press(move |wine: &mut Wine| wine.remove_program(remove.clone())),
                    );
                }
                items
            },
        )
        .ghost()
        .align_end()
    };
    container(
        column! {
            row! {
                picture(tile.icon.as_deref(), MaterialSymbol::APPS, ICON);
                column! {
                    text(tile.name.clone()).label().semibold().no_wrap().fill_width();
                    row! {
                        if tile.in_launcher {
                            badge(tr!("wine.programs.in-launcher")).tint(palette().accent);
                        }
                        if tile.hidden {
                            badge(tr!("wine.programs.hidden")).tint(palette().text_muted);
                        }
                    }
                    .gap(Space::TIGHT);
                }
                .gap(Space::TIGHT)
                .grow(1.0)
                .min_width(0.0);
                menu;
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width();
            row! {
                stat(MaterialSymbol::SCHEDULE, format::play_time(tile.play_seconds));
                stat(MaterialSymbol::HISTORY, last);
            }
            .gap(Space::NORMAL)
            .fill_width();
            action;
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .padding(Inset::all(Space::ROOMY))
    .surface()
    .radius(Corner::Panel)
    .border(1.0, palette().outline)
    .width(Length::px(CARD))
    .any()
}
