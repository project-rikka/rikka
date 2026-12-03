use std::cell::RefCell;

use rikka_app::prelude::*;
use rikka_terminal::{Config, TabBar};
use rikka_types::Choice;
use rikka_widgets::{column, dropdown, field, number_field, page, section, segmented, switch};

use crate::following::follow;

const WIDTH: f32 = 520.0;
const HEIGHT: f32 = 380.0;
const MIN_WIDTH: f32 = 360.0;
const MIN_HEIGHT: f32 = 260.0;

thread_local! {
    static OPEN: RefCell<Option<Sender<Settings>>> = const { RefCell::new(None) };
}

pub(crate) fn open() {
    let shown = OPEN.with_borrow(|open| {
        open.as_ref()
            .filter(|sender| sender.is_alive())
            .map(Sender::window)
    });
    match shown {
        Some(window) => request_window(WindowRequest::Raise(window)),
        None => open_window(window()),
    }
}

#[derive(State)]
pub(crate) struct Settings {
    config: Tracked<Config>,
    #[untracked]
    families: Vec<String>,
    choosing_family: Tracked<bool>,
}

impl Settings {
    fn new(sender: Sender<Settings>) -> Self {
        OPEN.with_borrow_mut(|open| *open = Some(sender));
        let config = Config::load();
        let mut families = rikka_text::installed_monospace_families();
        let chosen = config.font_family();
        if chosen != Config::DEFAULT_FONT_FAMILY && !families.iter().any(|family| family == chosen)
        {
            families.push(chosen.to_owned());
        }
        Self {
            config: Tracked::new(config),
            families,
            choosing_family: Tracked::new(false),
        }
    }

    fn start(&mut self) {
        follow(&self.config, |settings: &mut Settings| &mut settings.config);
    }

    fn chosen_family(&self) -> usize {
        let chosen = self.config.font_family();
        self.families
            .iter()
            .position(|family| family == chosen)
            .map_or(0, |index| index + 1)
    }

    fn choose_family(&mut self, index: usize) {
        self.choosing_family.set(false);
        let family = match index.checked_sub(1) {
            None => Config::DEFAULT_FONT_FAMILY,
            Some(at) => match self.families.get(at) {
                Some(family) => family.as_str(),
                None => return,
            },
        };
        let family = family.to_owned();
        self.config.set_font_family(&family);
    }

    fn choose_tab_bar(&mut self, index: usize) {
        if let Some(tab_bar) = TabBar::ALL.get(index) {
            self.config.set_tab_bar(*tab_bar);
        }
    }

    fn show_title_bar(&mut self, shown: bool) {
        self.config.set_title_bar(shown);
    }

    fn resize_font(&mut self, size: f32) {
        self.config.set_font_size(size.round() as i64);
    }
}

fn view(settings: &Settings) -> impl View {
    let config = &*settings.config;
    let families = std::iter::once(tr!("terminal.settings.font-default"))
        .chain(settings.families.iter().cloned().map(Label::from));
    let tab_bar = TabBar::ALL
        .iter()
        .position(|tab_bar| *tab_bar == config.tab_bar())
        .unwrap_or_default();
    let sizes = Config::FONT_SIZES;
    page([section(
        tr!("terminal.settings.appearance"),
        column! {
            field(
                tr!("terminal.settings.font"),
                dropdown(settings.chosen_family())
                    .options(families)
                    .open(*settings.choosing_family)
                    .on_toggle(|settings: &mut Settings, open: bool| settings.choosing_family.set(open))
                    .on_select(Settings::choose_family),
            );
            field(
                tr!("terminal.settings.font-size"),
                number_field(config.font_size())
                    .range(*sizes.start() as f32..=*sizes.end() as f32)
                    .step(1.0)
                    .decimals(0)
                    .on_commit(Settings::resize_font),
            );
            field(
                tr!("terminal.settings.tabs"),
                segmented(tab_bar)
                    .segments(TabBar::ALL.iter().map(|tab_bar| tab_bar_name(*tab_bar)))
                    .on_select(Settings::choose_tab_bar),
            );
            field(
                tr!("terminal.settings.title-bar"),
                switch(config.title_bar()).on_toggle(Settings::show_title_bar),
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )])
}

fn tab_bar_name(tab_bar: TabBar) -> Label {
    match tab_bar {
        TabBar::Always => tr!("terminal.settings.tab-bar.always"),
        TabBar::WithSeveral => tr!("terminal.settings.tab-bar.with-several"),
        TabBar::Never => tr!("terminal.settings.tab-bar.never"),
    }
}

fn window() -> Window<Settings> {
    Window::new(Settings::new, view)
        .title(tr!("terminal.settings.title"))
        .size(WIDTH, HEIGHT)
        .min_size(MIN_WIDTH, MIN_HEIGHT)
        .on_start(Settings::start)
}
