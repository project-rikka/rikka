mod dependencies;
mod logs;
mod programs;
mod settings;
mod tools;

use std::collections::HashSet;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};
use wine_bottles::{Bottle, DllMode};
use wine_runners::GameDatabase;
use wine_runtime::RuntimeId;

use crate::widgets::kind_symbol;
use crate::wine::{Confirm, JobKey, STAGE, Wine};

pub(crate) use logs::Logs;

const SHEET: f32 = 420.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
    #[default]
    Programs,
    Settings,
    Dependencies,
    Tools,
    Logs,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Programs,
        Tab::Settings,
        Tab::Dependencies,
        Tab::Tools,
        Tab::Logs,
    ];

    fn label(self) -> Label {
        match self {
            Tab::Programs => tr!("wine.tab.programs"),
            Tab::Settings => tr!("wine.tab.settings"),
            Tab::Dependencies => tr!("wine.tab.dependencies"),
            Tab::Tools => tr!("wine.tab.tools"),
            Tab::Logs => tr!("wine.tab.logs"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Rename,
    Duplicate,
}

pub(crate) struct Form {
    pub(crate) dll_name: TextDocument,
    pub(crate) dll_mode: DllMode,
    pub(crate) variable_name: TextDocument,
    pub(crate) variable_value: TextDocument,
    pub(crate) game_query: TextDocument,
    pub(crate) suggestions: Vec<(String, String)>,
}

impl Default for Form {
    fn default() -> Form {
        Form {
            dll_name: TextDocument::new(""),
            dll_mode: DllMode::NativeThenBuiltin,
            variable_name: TextDocument::new(""),
            variable_value: TextDocument::new(""),
            game_query: TextDocument::new(""),
            suggestions: Vec::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Files {
    pub(crate) icons: HashSet<String>,
    pub(crate) verbs: Vec<String>,
}

#[derive(Default)]
pub(crate) struct BottlePage {
    pub(crate) tab: Tab,
    pub(crate) show_hidden: bool,
    pub(crate) naming: Option<(Naming, TextDocument)>,
    pub(crate) form: Form,
    pub(crate) logs: Logs,
    pub(crate) games: Option<(String, Arc<GameDatabase>)>,
    pub(crate) files: Files,
}

impl Wine {
    pub(crate) fn selected_bottle(&self) -> Option<&Bottle> {
        self.selected.as_deref().and_then(|id| self.bottle(id))
    }

    pub(crate) fn load_bottle_files(&mut self) {
        let Some(bottle) = self.selected_bottle().cloned() else {
            return;
        };
        spawn_blocking_keyed(
            "wine-bottle-files",
            move || Files {
                icons: bottle
                    .config
                    .programs
                    .iter()
                    .filter(|program| bottle.icon(&program.id).is_file())
                    .map(|program| program.id.clone())
                    .collect(),
                verbs: bottle.installed_verbs(),
            },
            |wine: &mut Wine, files: Files| wine.bottle.files = files,
        );
    }

    pub(crate) fn bottle_opened(&mut self) {
        self.load_bottle_files();
        match self.bottle.tab {
            Tab::Logs => self.load_log_files(),
            Tab::Settings => self.load_games(),
            Tab::Programs | Tab::Dependencies | Tab::Tools => {}
        }
    }

    pub(crate) fn bottle_ended(&mut self) {
        if self.bottle.tab == Tab::Logs {
            self.load_log_files();
        }
    }

    fn set_tab(&mut self, at: usize) {
        if let Some(tab) = Tab::ALL.get(at) {
            self.bottle.tab = *tab;
            self.bottle_opened();
        }
    }

    fn begin_naming(&mut self, naming: Naming) {
        let Some(bottle) = self.selected_bottle() else {
            return;
        };
        let suggested = match naming {
            Naming::Rename => bottle.config.name.clone(),
            Naming::Duplicate => {
                tr!("wine.bottle.copy-name", name = bottle.config.name.as_str()).to_string()
            }
        };
        self.bottle.naming = Some((naming, TextDocument::new(&suggested)));
    }

    fn cancel_naming(&mut self) {
        self.bottle.naming = None;
    }

    fn accept_naming(&mut self) {
        let Some((naming, document)) = self.bottle.naming.take() else {
            return;
        };
        let name = document.text().trim().to_owned();
        let Some(id) = self.selected.clone() else {
            return;
        };
        if name.is_empty() {
            return;
        }
        match naming {
            Naming::Rename => self.edit_bottle(&id, move |config| config.name = name),
            Naming::Duplicate => {
                let Some(services) = self.services() else {
                    return;
                };
                let now = jiff::Timestamp::now().as_second();
                spawn_blocking(
                    move || services.bottles.duplicate(&id, &name, now),
                    |wine: &mut Wine, copied: wine_bottles::Result<Bottle>| match copied {
                        Ok(bottle) => {
                            let id = bottle.id.clone();
                            wine.replace_bottle(bottle);
                            wine.open_bottle(id);
                        }
                        Err(error) => wine.fail(error.to_string()),
                    },
                );
            }
        }
    }

    fn open_folder(&mut self) {
        let Some(bottle) = self.selected_bottle() else {
            return;
        };
        let folder = match bottle.drive_c().is_dir() {
            true => bottle.drive_c(),
            false => bottle.path.clone(),
        };
        if let Err(error) = rikka_open::open(&folder.display().to_string()) {
            self.fail(error.to_string());
        }
    }

    fn stop_bottle(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let records = self.runs_of(&id).into_iter().cloned().collect();
        self.stop_runs(records);
    }
}

pub(crate) fn view(wine: &Wine) -> Element {
    let Some(bottle) = wine.selected_bottle() else {
        return status_page(MaterialSymbol::WINE_BAR, tr!("wine.bottle.none"))
            .fill()
            .any();
    };
    let tab = wine.bottle.tab;
    let body = match tab {
        Tab::Programs => programs::view(wine, bottle),
        Tab::Settings => settings::view(wine, bottle),
        Tab::Dependencies => dependencies::view(wine, bottle),
        Tab::Tools => tools::view(),
        Tab::Logs => logs::view(wine),
    };
    column! {
        header(wine, bottle);
        container(
            segmented(Tab::ALL.iter().position(|shown| *shown == tab).unwrap_or_default())
                .segments(Tab::ALL.map(Tab::label))
                .on_select(Wine::set_tab)
                .fill_width(),
        )
        .padding(Inset::xy(Space::WIDE, Space::NONE));
        page_stack(tab as usize, body).grow(1.0).fill_width();
    }
    .gap(Space::ROOMY)
    .fill()
    .any()
}

fn header(wine: &Wine, bottle: &Bottle) -> Element {
    let runner = wine.runner(&bottle.config.runner).map_or_else(
        || {
            tr!(
                "wine.bottle.runner-missing",
                runner = bottle.config.runner.as_str()
            )
        },
        |runner| Label::from(runner.display_name.clone()),
    );
    let running = !wine.runs_of(&bottle.id).is_empty();
    let symbol = kind_symbol(bottle.config.kind);
    let deleted = bottle.id.clone();
    let preparing = RuntimeId::ALL
        .into_iter()
        .find_map(|id| Some((id, wine.job(&JobKey::Runtime(id))?.progress)));
    let preparing = collapsible(preparing.map(|(id, shown)| {
        row! {
            match shown.and_then(|shown| shown.fraction) {
                Some(fraction) => progress(fraction).width(Length::px(220.0)).any(),
                None => progress_indeterminate().width(Length::px(220.0)).any(),
            };
            text(tr!("wine.bottle.preparing-runtime", runtime = id.label())).caption().muted();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::WIDE, Space::NONE))
        .fill_width()
    }))
    .lead(Space::SNUG)
    .fill_width();
    let top = row! {
        crate::widgets::picture(None, symbol, 52.0);
        column! {
            motion::swap(bottle.config.name.clone(), text(bottle.config.name.clone()).title().bold().no_wrap());
            text(runner).caption().muted().no_wrap();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        motion::swap(
            running,
            match running {
                true => button(labelled(MaterialSymbol::STOP, tr!("wine.action.stop-all")))
                    .danger()
                    .on_press(Wine::stop_bottle)
                    .any(),
                false => spacer().any(),
            },
        );
        button(labelled(MaterialSymbol::PLAY_ARROW, tr!("wine.programs.run-file")))
            .primary()
            .on_press(Wine::choose_file_to_run);
        menu_button(icon(MaterialSymbol::MORE_VERT).extent(Length::px(18.0)), move |_: &mut Wine| {
            let deleted = deleted.clone();
            vec![
                menu_item(tr!("wine.bottle.open-folder"))
                    .icon(MaterialSymbol::FOLDER_OPEN)
                    .on_press(Wine::open_folder),
                menu_item(tr!("wine.bottle.rename"))
                    .icon(MaterialSymbol::EDIT)
                    .on_press(|wine: &mut Wine| wine.begin_naming(Naming::Rename)),
                menu_item(tr!("wine.bottle.duplicate"))
                    .icon(MaterialSymbol::CONTENT_COPY)
                    .on_press(|wine: &mut Wine| wine.begin_naming(Naming::Duplicate)),
                menu_separator(),
                menu_item(tr!("wine.bottle.delete"))
                    .icon(MaterialSymbol::DELETE)
                    .on_press(move |wine: &mut Wine| wine.ask(Confirm::DeleteBottle(deleted.clone()))),
            ]
        })
        .ghost()
        .align_end();
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::edges(Space::WIDE, Space::WIDE, Space::NONE, Space::WIDE))
    .fill_width();
    column! {
        top;
        preparing;
    }
    .fill_width()
    .any()
}

pub(crate) fn sheets(wine: &Wine) -> Vec<Element> {
    let Some((naming, document)) = &wine.bottle.naming else {
        return Vec::new();
    };
    let (heading, action) = match naming {
        Naming::Rename => (tr!("wine.bottle.rename"), tr!("wine.action.rename")),
        Naming::Duplicate => (tr!("wine.bottle.duplicate"), tr!("wine.action.duplicate")),
    };
    sheet(
        column! {
            text(heading).label().semibold();
            text_field(document)
                .placeholder(tr!("wine.create.name"))
                .autofocus(true)
                .on_change(|| {})
                .on_submit(Wine::accept_naming)
                .fill_width();
            row! {
                spacer().grow(1.0);
                button(text(tr!("wine.action.cancel"))).ghost().on_press(Wine::cancel_naming);
                button(text(action))
                    .primary()
                    .enabled(!document.text().trim().is_empty())
                    .on_press(Wine::accept_naming);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::ROOMY)
        .padding(20.0)
        .fill_width(),
    )
    .width(SHEET)
    .on_dismiss(Wine::cancel_naming)
    .keyed("wine-naming")
    .centered_on(STAGE)
    .with_scrim()
}
