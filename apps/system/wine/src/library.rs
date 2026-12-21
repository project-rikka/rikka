use std::rc::Rc;

use crate::format;
use crate::run::Invocation;
use crate::widgets::kind_symbol;
use crate::wine::{JobKey, Page, STAGE, Wine};
use rikka_app::prelude::*;
use rikka_ui::{Element, hash_of};
use rikka_widgets::{column, row};
use wine_bottles::{Bottle, Kind};

const CARD: f32 = 260.0;
const SHEET: f32 = 460.0;
const KINDS: [Kind; 2] = [Kind::Game, Kind::Application];

pub(crate) struct Creating {
    pub(crate) name: TextDocument,
    pub(crate) kind: Kind,
    pub(crate) runner: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    id: String,
    name: String,
    kind: Kind,
    runner: String,
    programs: usize,
    play_seconds: u64,
    running: bool,
}

impl Wine {
    pub(crate) fn begin_creating(&mut self) {
        let runner = self
            .usable_runners()
            .first()
            .map(|runner| runner.name.clone());
        if runner.is_none() {
            self.load_releases(false);
        }
        self.creating = Some(Creating {
            name: TextDocument::new(""),
            kind: Kind::Game,
            runner,
        });
    }

    fn cancel_creating(&mut self) {
        self.creating = None;
    }

    fn pick_kind(&mut self, at: usize) {
        if let (Some(creating), Some(kind)) = (&mut self.creating, KINDS.get(at)) {
            creating.kind = *kind;
        }
    }

    fn pick_creation_runner(&mut self, at: usize) {
        let name = self
            .usable_runners()
            .get(at)
            .map(|runner| runner.name.clone());
        if let Some(creating) = &mut self.creating {
            creating.runner = name;
        }
    }

    fn install_recommended(&mut self) {
        match self.recommended_release().cloned() {
            Some(release) => self.install_runner(release, true),
            None => {
                self.load_releases(false);
                self.tell(tr!("wine.create.fetching"));
            }
        }
    }

    fn create_bottle(&mut self) {
        let Some(creating) = &self.creating else {
            return;
        };
        let name = creating.name.text().trim().to_owned();
        let Some(runner) = creating.runner.clone() else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let kind = creating.kind;
        let Some(services) = self.services() else {
            return;
        };
        self.creating = None;
        let now = jiff::Timestamp::now().as_second();
        spawn_blocking(
            move || services.bottles.create(&name, kind, &runner, now),
            |wine: &mut Wine, created: wine_bottles::Result<Bottle>| match created {
                Ok(bottle) => {
                    let id = bottle.id.clone();
                    wine.replace_bottle(bottle);
                    wine.open_bottle(id.clone());
                    wine.launch(&id, Invocation::Prepare);
                }
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }

    pub(crate) fn open_bottle(&mut self, id: String) {
        if self.selected.as_deref() != Some(id.as_str()) {
            self.bottle = crate::bottle::BottlePage::default();
        }
        self.selected = Some(id);
        self.go(Page::Bottle);
        self.bottle_opened();
    }
}

pub(crate) fn view(wine: &Wine) -> Element {
    let header = row! {
        text(tr!("wine.bottles.title")).title().bold().grow(1.0);
        button(labelled(MaterialSymbol::ADD, tr!("wine.bottles.new")))
            .primary()
            .on_press(Wine::begin_creating);
    }
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::ROOMY,
        Space::WIDE,
    ))
    .fill_width();
    let tiles: Rc<[Tile]> = wine
        .bottles
        .iter()
        .map(|bottle| Tile {
            id: bottle.id.clone(),
            name: bottle.config.name.clone(),
            kind: bottle.config.kind,
            runner: wine.runner(&bottle.config.runner).map_or_else(
                || bottle.config.runner.clone(),
                |runner| runner.display_name.clone(),
            ),
            programs: bottle
                .config
                .programs
                .iter()
                .filter(|program| !program.hidden)
                .count(),
            play_seconds: bottle
                .config
                .programs
                .iter()
                .map(|program| program.play_seconds)
                .sum(),
            running: !wine.runs_of(&bottle.id).is_empty(),
        })
        .collect();
    let named = Rc::clone(&tiles);
    let body = match tiles.is_empty() {
        true => motion::swap(
            "empty",
            status_page(MaterialSymbol::WINE_BAR, tr!("wine.bottles.empty"))
                .action(
                    button(text(tr!("wine.bottles.new")))
                        .primary()
                        .on_press(Wine::begin_creating),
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
        header;
        body;
    }
    .fill()
    .any()
}

fn tile(tile: &Tile) -> Element {
    let opened = tile.id.clone();
    let symbol = kind_symbol(tile.kind);
    hover_lift(
        container(
            column! {
                row! {
                    crate::widgets::picture(None, symbol, 48.0);
                    column! {
                        text(tile.name.clone()).label().semibold().no_wrap().fill_width();
                        text(tile.runner.clone()).caption().muted().no_wrap().fill_width();
                    }
                    .gap(Space::HAIR)
                    .grow(1.0)
                    .min_width(0.0);
                    if tile.running {
                        badge(tr!("wine.run.running")).tint(palette().success);
                    }
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center)
                .fill_width();
                row! {
                    stat(MaterialSymbol::APPS, tr!("wine.bottles.programs", count = &tile.programs.to_string()));
                    stat(MaterialSymbol::SCHEDULE, format::play_time(tile.play_seconds));
                }
                .gap(Space::NORMAL)
                .fill_width();
            }
            .gap(Space::NORMAL)
            .fill_width(),
        )
        .padding(Inset::all(Space::ROOMY))
        .surface()
        .radius(Corner::Panel)
        .border(1.0, palette().outline)
        .on_press(move |wine: &mut Wine| wine.open_bottle(opened.clone()))
        .fill_width(),
    )
    .width(Length::px(CARD))
    .any()
}

pub(crate) fn creating_sheet(wine: &Wine) -> Vec<Element> {
    let Some(creating) = &wine.creating else {
        return Vec::new();
    };
    let runners = wine.usable_runners();
    let chosen = creating
        .runner
        .as_deref()
        .and_then(|name| runners.iter().position(|runner| runner.name == name));
    let installing = wine
        .recommended_release()
        .and_then(|release| wine.job(&JobKey::Runner(release.tag.clone())))
        .map(|job| job.progress.and_then(|progress| progress.fraction));
    let runner_field = match (runners.is_empty(), installing) {
        (_, Some(fraction)) => motion::swap(
            "installing",
            column! {
                match fraction {
                    Some(fraction) => progress(fraction).fill_width().any(),
                    None => progress_indeterminate().fill_width().any(),
                };
                text(tr!("wine.create.installing-runner")).caption().muted();
            }
            .gap(Space::TIGHT)
            .fill_width(),
        ),
        (true, None) => motion::swap(
            "none",
            row! {
                text(tr!("wine.create.no-runner")).caption().muted().grow(1.0);
                button(labelled(MaterialSymbol::DOWNLOAD, tr!("wine.create.install-recommended")))
                    .secondary()
                    .on_press(Wine::install_recommended);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        ),
        (false, None) => motion::swap(
            "choose",
            combo(chosen)
                .options(runners.iter().map(|runner| runner.display_name.clone()))
                .on_select(Wine::pick_creation_runner)
                .fill_width(),
        ),
    };
    let ready = !creating.name.text().trim().is_empty() && creating.runner.is_some();
    sheet(
        column! {
            text(tr!("wine.bottles.new")).label().semibold();
            text_field(&creating.name)
                .placeholder(tr!("wine.create.name"))
                .autofocus(true)
                .on_change(|| {})
                .on_submit(Wine::create_bottle)
                .fill_width();
            segmented(KINDS.iter().position(|kind| *kind == creating.kind).unwrap_or_default())
                .segments([tr!("wine.kind.game"), tr!("wine.kind.application")])
                .on_select(Wine::pick_kind)
                .fill_width();
            text(tr!("wine.create.runner")).label();
            runner_field;
            row! {
                spacer().grow(1.0);
                button(text(tr!("wine.action.cancel"))).ghost().on_press(Wine::cancel_creating);
                button(text(tr!("wine.action.create")))
                    .primary()
                    .enabled(ready)
                    .on_press(Wine::create_bottle);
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
    .on_dismiss(Wine::cancel_creating)
    .keyed("wine-creating")
    .centered_on(STAGE)
    .with_scrim()
}
