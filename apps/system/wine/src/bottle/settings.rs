use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};
use wine_bottles::{
    Bottle, BottleConfig, Display, DllMode, DllOverride, Language, Overlay, Variable,
    WindowsVersion,
};
use wine_launch::GpuVendor;
use wine_runners::{GameDatabase, Runner};

use crate::wine::Wine;

const OVERLAYS: [Overlay; 3] = [Overlay::Off, Overlay::Frames, Overlay::Detailed];
const DISPLAYS: [Display; 2] = [Display::Wayland, Display::X11];
const DEFAULT_LIMIT: u32 = 60;
const SUGGESTIONS: usize = 6;
const PICKER: f32 = 240.0;

impl Wine {
    pub(super) fn load_games(&mut self) {
        if let Some(runner) = self
            .selected_bottle()
            .and_then(|bottle| self.runner(&bottle.config.runner))
            .cloned()
        {
            self.load_games_of(runner);
        }
    }

    fn load_games_of(&mut self, runner: Runner) {
        if self
            .bottle
            .games
            .as_ref()
            .is_some_and(|(name, _)| *name == runner.name)
        {
            return;
        }
        spawn_blocking(
            move || {
                (
                    runner.name.clone(),
                    Arc::new(GameDatabase::open(&runner.path)),
                )
            },
            |wine: &mut Wine, games: (String, Arc<GameDatabase>)| wine.bottle.games = Some(games),
        );
    }

    fn change(&mut self, change: impl FnOnce(&mut BottleConfig) + Send + 'static) {
        if let Some(id) = self.selected.clone() {
            self.edit_bottle(&id, change);
        }
    }

    fn pick_runner(&mut self, at: usize) {
        let Some(runner) = self
            .usable_runners()
            .get(at)
            .map(|runner| (*runner).clone())
        else {
            return;
        };
        let name = runner.name.clone();
        self.change(move |config| config.runner = name);
        self.bottle.games = None;
        self.bottle.form.suggestions.clear();
        self.load_games_of(runner);
    }

    fn suggest_games(&mut self) {
        let query = self.bottle.form.game_query.text().to_owned();
        self.bottle.form.suggestions = self
            .bottle
            .games
            .as_ref()
            .map(|(_, games)| {
                games
                    .search(&query, SUGGESTIONS)
                    .into_iter()
                    .map(|game| (game.title.clone(), game.umu_id.clone()))
                    .collect()
            })
            .unwrap_or_default();
    }

    fn pick_game(&mut self, umu_id: String) {
        self.bottle.form.game_query = TextDocument::new("");
        self.bottle.form.suggestions.clear();
        self.change(move |config| config.game_id = Some(umu_id));
    }

    fn add_override(&mut self) {
        let name = self.bottle.form.dll_name.text().trim().to_ascii_lowercase();
        let name = name.trim_end_matches(".dll").to_owned();
        if name.is_empty() || name.contains(['\\', '/', '"']) {
            return;
        }
        let mode = self.bottle.form.dll_mode;
        self.bottle.form.dll_name = TextDocument::new("");
        self.change(move |config| {
            config
                .settings
                .dll_overrides
                .retain(|known| known.name != name);
            config
                .settings
                .dll_overrides
                .push(DllOverride { name, mode });
        });
    }

    fn add_variable(&mut self) {
        let name = self.bottle.form.variable_name.text().trim().to_owned();
        if name.is_empty() || name.contains(['=', ' ', '\0']) {
            return;
        }
        let value = self.bottle.form.variable_value.text().to_owned();
        self.bottle.form.variable_name = TextDocument::new("");
        self.bottle.form.variable_value = TextDocument::new("");
        self.change(move |config| {
            config
                .settings
                .environment
                .retain(|known| known.name != name);
            config.settings.environment.push(Variable { name, value });
        });
    }
}

pub(super) fn view(wine: &Wine, bottle: &Bottle) -> Element {
    let settings = &bottle.config.settings;
    let runners = wine.usable_runners();
    let runner = wine.runner(&bottle.config.runner);
    let chosen = runners
        .iter()
        .position(|known| known.name == bottle.config.runner);
    let wayland_ready = runner.is_none_or(|runner| runner.capabilities.wayland);
    let host = wine.host.as_ref();
    let nvidia = host.is_none_or(|host| host.has_gpu(GpuVendor::Nvidia));
    let amd = host.is_none_or(|host| host.has_gpu(GpuVendor::Amd));
    let limit = settings.frame_limit;

    let runner_card = card(
        column! {
            field(
                tr!("wine.settings.runner"),
                combo(chosen)
                    .options(runners.iter().map(|known| known.display_name.clone()))
                    .placeholder(tr!("wine.bottle.runner-missing", runner = bottle.config.runner.as_str()))
                    .on_select(Wine::pick_runner)
                    .width(Length::px(PICKER)),
            );
            field(
                tr!("wine.settings.windows"),
                combo(WindowsVersion::ALL.iter().position(|version| *version == settings.windows_version))
                    .options(WindowsVersion::ALL.map(windows_label))
                    .on_select(|wine: &mut Wine, at: usize| {
                        if let Some(version) = WindowsVersion::ALL.get(at).copied() {
                            wine.change(move |config| config.settings.windows_version = version);
                        }
                    })
                    .width(Length::px(PICKER)),
            );
            field(
                tr!("wine.settings.language"),
                combo(language_choices().position(|choice| choice == settings.language))
                    .options(language_choices().map(language_label))
                    .on_select(|wine: &mut Wine, at: usize| {
                        if let Some(language) = language_choices().nth(at) {
                            wine.change(move |config| config.settings.language = language);
                        }
                    })
                    .width(Length::px(PICKER)),
            );
            text(tr!("wine.settings.registry-hint")).caption().muted().fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    );

    let display_card = card(
        column! {
            field(
                tr!("wine.settings.display"),
                segmented(DISPLAYS.iter().position(|display| *display == settings.display).unwrap_or_default())
                    .segments([tr!("wine.settings.wayland"), tr!("wine.settings.x11")])
                    .on_select(|wine: &mut Wine, at: usize| {
                        if let Some(display) = DISPLAYS.get(at).copied() {
                            wine.change(move |config| config.settings.display = display);
                        }
                    }),
            );
            collapsible((!wayland_ready && settings.display == Display::Wayland).then(|| {
                text(tr!("wine.settings.no-wayland")).caption().color(palette().warning).fill_width()
            }))
            .fill_width();
            field(
                tr!("wine.settings.hdr"),
                switch(settings.hdr).on_toggle(|wine: &mut Wine, on: bool| {
                    wine.change(move |config| config.settings.hdr = on);
                }),
            );
            field(
                tr!("wine.settings.frame-limit"),
                switch(limit.is_some()).on_toggle(|wine: &mut Wine, on: bool| {
                    wine.change(move |config| config.settings.frame_limit = on.then_some(DEFAULT_LIMIT));
                }),
            );
            collapsible(limit.map(|limit| {
                field(
                    tr!("wine.settings.frames-per-second"),
                    number_field(limit as f32)
                        .range(10.0..=1000.0)
                        .step(1.0)
                        .decimals(0)
                        .unit(tr!("wine.settings.fps"))
                        .on_commit(|wine: &mut Wine, value: f32| {
                            let value = value.round().clamp(10.0, 1000.0) as u32;
                            wine.change(move |config| config.settings.frame_limit = Some(value));
                        })
                        .width(Length::px(PICKER)),
                )
            }))
            .fill_width();
            field(
                tr!("wine.settings.overlay"),
                segmented(OVERLAYS.iter().position(|overlay| *overlay == settings.overlay).unwrap_or_default())
                    .segments([
                        tr!("wine.settings.overlay-off"),
                        tr!("wine.settings.overlay-frames"),
                        tr!("wine.settings.overlay-detailed"),
                    ])
                    .on_select(|wine: &mut Wine, at: usize| {
                        if let Some(overlay) = OVERLAYS.get(at).copied() {
                            wine.change(move |config| config.settings.overlay = overlay);
                        }
                    }),
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    );

    let performance_card = card(
        column! {
            field(
                tr!("wine.settings.performance"),
                switch(settings.performance_mode).on_toggle(|wine: &mut Wine, on: bool| {
                    wine.change(move |config| config.settings.performance_mode = on);
                }),
            );
            if nvidia {
                field(
                    tr!("wine.settings.dlss"),
                    switch(settings.upscalers.dlss).on_toggle(|wine: &mut Wine, on: bool| {
                        wine.change(move |config| config.settings.upscalers.dlss = on);
                    }),
                );
            }
            if amd {
                field(
                    tr!("wine.settings.fsr4"),
                    switch(settings.upscalers.fsr4).on_toggle(|wine: &mut Wine, on: bool| {
                        wine.change(move |config| config.settings.upscalers.fsr4 = on);
                    }),
                );
            }
            field(
                tr!("wine.settings.xess"),
                switch(settings.upscalers.xess).on_toggle(|wine: &mut Wine, on: bool| {
                    wine.change(move |config| config.settings.upscalers.xess = on);
                }),
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    );

    let body = column! {
        heading(tr!("wine.settings.compatibility"));
        runner_card;
        heading(tr!("wine.settings.graphics"));
        display_card;
        heading(tr!("wine.settings.performance-title"));
        performance_card;
        heading(tr!("wine.settings.game-profile"));
        game_card(wine, bottle);
        heading(tr!("wine.settings.overrides"));
        overrides_card(wine, bottle);
        heading(tr!("wine.settings.environment"));
        environment_card(wine, bottle);
        heading(tr!("wine.settings.diagnostics"));
        card(
            column! {
                field(
                    tr!("wine.settings.detailed-log"),
                    switch(settings.detailed_log).on_toggle(|wine: &mut Wine, on: bool| {
                        wine.change(move |config| config.settings.detailed_log = on);
                    }),
                );
            }
            .gap(Space::NORMAL)
            .fill_width(),
        );
    }
    .gap(Space::NORMAL)
    .padding(Inset::edges(
        Space::NONE,
        Space::WIDE,
        Space::WIDE,
        Space::WIDE,
    ))
    .max_width(860.0)
    .fill_width();
    scrollable(body).fill().any()
}

fn windows_label(version: WindowsVersion) -> Label {
    match version {
        WindowsVersion::Windows11 => tr!("wine.windows.11"),
        WindowsVersion::Windows10 => tr!("wine.windows.10"),
        WindowsVersion::Windows81 => tr!("wine.windows.81"),
        WindowsVersion::Windows7 => tr!("wine.windows.7"),
    }
}

fn language_choices() -> impl Iterator<Item = Option<Language>> {
    std::iter::once(None).chain(Language::ALL.map(Some))
}

fn language_label(language: Option<Language>) -> Label {
    let Some(language) = language else {
        return tr!("wine.settings.language-system");
    };
    Label::from(match language {
        Language::Indonesian => "Bahasa Indonesia",
        Language::Czech => "Čeština",
        Language::Danish => "Dansk",
        Language::German => "Deutsch",
        Language::EnglishUnitedKingdom => "English (United Kingdom)",
        Language::EnglishUnitedStates => "English (United States)",
        Language::SpanishSpain => "Español (España)",
        Language::SpanishMexico => "Español (México)",
        Language::French => "Français",
        Language::Italian => "Italiano",
        Language::Hungarian => "Magyar",
        Language::Dutch => "Nederlands",
        Language::Norwegian => "Norsk bokmål",
        Language::Polish => "Polski",
        Language::PortugueseBrazil => "Português (Brasil)",
        Language::PortuguesePortugal => "Português (Portugal)",
        Language::Finnish => "Suomi",
        Language::Swedish => "Svenska",
        Language::Vietnamese => "Tiếng Việt",
        Language::Turkish => "Türkçe",
        Language::Greek => "Ελληνικά",
        Language::Russian => "Русский",
        Language::Ukrainian => "Українська",
        Language::Hebrew => "עברית",
        Language::Arabic => "العربية",
        Language::Thai => "ไทย",
        Language::Korean => "한국어",
        Language::Japanese => "日本語",
        Language::ChineseSimplified => "简体中文",
        Language::ChineseTraditional => "繁體中文",
    })
}

fn mode_label(mode: DllMode) -> Label {
    match mode {
        DllMode::NativeThenBuiltin => tr!("wine.dll.native-then-builtin"),
        DllMode::Native => tr!("wine.dll.native"),
        DllMode::BuiltinThenNative => tr!("wine.dll.builtin-then-native"),
        DllMode::Builtin => tr!("wine.dll.builtin"),
        DllMode::Disabled => tr!("wine.dll.disabled"),
    }
}

fn game_card(wine: &Wine, bottle: &Bottle) -> Element {
    let games = wine
        .bottle
        .games
        .as_ref()
        .map(|(_, games)| Arc::clone(games));
    let current = bottle.config.game_id.clone();
    let title = match (&current, &games) {
        (Some(id), Some(games)) => games.by_id(id).map_or_else(
            || Label::from(id.clone()),
            |game| Label::from(game.title.clone()),
        ),
        (Some(id), None) => Label::from(id.clone()),
        (None, _) => tr!("wine.settings.game-generic"),
    };
    let available = games.as_ref().is_some_and(|games| !games.is_empty());
    card(
        column! {
            row! {
                motion::swap(title.to_string(), text(title).label().semibold())
                    .grow(1.0)
                    .min_width(0.0);
                if current.is_some() {
                    button(text(tr!("wine.action.clear")))
                        .ghost()
                        .on_press(|wine: &mut Wine| wine.change(|config| config.game_id = None));
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            match available {
                true => search_field(&wine.bottle.form.game_query)
                    .placeholder(tr!("wine.settings.game-search"))
                    .on_change(Wine::suggest_games)
                    .fill_width()
                    .any(),
                false => text(tr!("wine.settings.game-unavailable")).caption().muted().any(),
            };
            column_of(wine.bottle.form.suggestions.iter().cloned().map(|(title, id)| {
                let picked = id.clone();
                container(
                    column! {
                        text(title).label();
                        text(id).caption().muted();
                    }
                    .gap(Space::HAIR),
                )
                .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
                .radius(Corner::Item)
                    .on_press(move |wine: &mut Wine| wine.pick_game(picked.clone()))
                    .fill_width()
                    .any()
            }))
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn overrides_card(wine: &Wine, bottle: &Bottle) -> Element {
    let rows = bottle.config.settings.dll_overrides.iter().map(|item| {
        let name = item.name.clone();
        let removed = item.name.clone();
        row! {
            text(item.name.clone()).label().grow(1.0).min_width(0.0);
            combo(DllMode::ALL.iter().position(|mode| *mode == item.mode))
                .options(DllMode::ALL.map(mode_label))
                .on_select(move |wine: &mut Wine, at: usize| {
                    let name = name.clone();
                    if let Some(mode) = DllMode::ALL.get(at).copied() {
                        wine.change(move |config| {
                            if let Some(found) = config.settings.dll_overrides.iter_mut().find(|known| known.name == name) {
                                found.mode = mode;
                            }
                        });
                    }
                })
                .width(Length::px(PICKER));
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
                .ghost()
                .icon_only()
                .on_press(move |wine: &mut Wine| {
                    let removed = removed.clone();
                    wine.change(move |config| config.settings.dll_overrides.retain(|known| known.name != removed));
                });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any()
    });
    let form = &wine.bottle.form;
    card(
        column! {
            column_of(rows.collect::<Vec<_>>()).gap(Space::TIGHT).fill_width();
            row! {
                text_field(&form.dll_name)
                    .placeholder(tr!("wine.settings.dll-name"))
                    .on_change(|| {})
                    .on_submit(Wine::add_override)
                    .grow(1.0);
                combo(DllMode::ALL.iter().position(|mode| *mode == form.dll_mode))
                    .options(DllMode::ALL.map(mode_label))
                    .on_select(|wine: &mut Wine, at: usize| {
                        if let Some(mode) = DllMode::ALL.get(at).copied() {
                            wine.bottle.form.dll_mode = mode;
                        }
                    })
                    .width(Length::px(PICKER));
                button(labelled(MaterialSymbol::ADD, tr!("wine.action.add")))
                    .secondary()
                    .on_press(Wine::add_override);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn environment_card(wine: &Wine, bottle: &Bottle) -> Element {
    let rows = bottle.config.settings.environment.iter().map(|variable| {
        let removed = variable.name.clone();
        row! {
            text(format!("{}={}", variable.name, variable.value)).label().tabular().grow(1.0).min_width(0.0);
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
                .ghost()
                .icon_only()
                .on_press(move |wine: &mut Wine| {
                    let removed = removed.clone();
                    wine.change(move |config| config.settings.environment.retain(|known| known.name != removed));
                });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any()
    });
    let form = &wine.bottle.form;
    card(
        column! {
            column_of(rows.collect::<Vec<_>>()).gap(Space::TIGHT).fill_width();
            row! {
                text_field(&form.variable_name)
                    .placeholder(tr!("wine.settings.variable-name"))
                    .on_change(|| {})
                    .on_submit(Wine::add_variable)
                    .width(Length::px(PICKER));
                text_field(&form.variable_value)
                    .placeholder(tr!("wine.settings.variable-value"))
                    .on_change(|| {})
                    .on_submit(Wine::add_variable)
                    .grow(1.0);
                button(labelled(MaterialSymbol::ADD, tr!("wine.action.add")))
                    .secondary()
                    .on_press(Wine::add_variable);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}
