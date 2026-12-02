use rikka_app::prelude::*;
use rikka_settings::session::appearance;
use rikka_theme::{MaterialYou, Theme, ThemeRegistry, Variant};
use rikka_widgets::column;

use crate::appearance::glass::{background, glass};
use crate::appearance::material::material;
use crate::appearance::themes::{self, Installed};
use crate::appearance::wallpapers::{self, Wallpapers};
use crate::controls::{Choices, choice, flag_or};
use crate::domain::{Domain, domain_page};
use crate::notice::domain_notice;
use crate::page::Page;
use crate::pending::Pending;
use crate::session::Session;

const MATERIAL: &str = "settings-appearance-material";

const POSITIONS: Choices = &[
    (
        appearance::TASKBAR_TOP,
        "settings.appearance.taskbar-positions.top",
    ),
    (
        appearance::TASKBAR_BOTTOM,
        "settings.appearance.taskbar-positions.bottom",
    ),
    (
        appearance::TASKBAR_LEFT,
        "settings.appearance.taskbar-positions.left",
    ),
    (
        appearance::TASKBAR_RIGHT,
        "settings.appearance.taskbar-positions.right",
    ),
];

#[derive(State)]
pub(crate) struct Appearance {
    themes: Vec<Installed>,
    tab: Option<Variant>,
    domain: Domain,
    wallpapers: Wallpapers,
}

impl Page for Appearance {
    fn opened(&mut self, _: &Pending, session: &Session) {
        self.tab = None;
        self.domain.open::<Self>(session);
        self.wallpapers.watch();
    }

    fn closed(&mut self) {
        self.wallpapers.conceal();
    }
}

domain_page!(Appearance);

impl Appearance {
    pub(crate) fn new(installed: Option<&ThemeRegistry>) -> Self {
        Self {
            themes: themes::installed(installed),
            tab: None,
            domain: Domain::new(appearance::DOMAIN),
            wallpapers: Wallpapers::new(),
        }
    }

    pub(crate) fn reveal_wallpapers(&mut self) {
        self.wallpapers.reveal();
    }

    pub(super) fn show(&mut self, variant: Variant) {
        self.tab = Some(variant);
    }

    pub(super) fn wear(&mut self, index: usize) {
        match self.themes.get(index).map(Installed::slug) {
            Some(Theme::LIGHT_SLUG) => self.domain.reset(appearance::THEME),
            Some(slug) => self.domain.set(appearance::THEME, slug),
            None => {}
        }
    }

    pub(super) fn number(&self, key: &str, absent: f64) -> f32 {
        self.domain.get(key).unwrap_or(absent) as f32
    }

    fn shown(&self, worn: Option<&Installed>) -> Variant {
        self.tab
            .or_else(|| worn.map(Installed::variant))
            .unwrap_or(Variant::Light)
    }

    fn worn(&self) -> Option<usize> {
        let slug = self.domain.non_empty_string(appearance::THEME);
        let slug = slug.as_deref().unwrap_or(Theme::LIGHT_SLUG);
        self.themes.iter().position(|theme| theme.slug() == slug)
    }

    fn material(&self) -> MaterialYou {
        self.domain
            .store()
            .map_or_else(MaterialYou::default, |store| {
                rikka_appearance::Appearance::read(store).material()
            })
    }

    fn showing(&self) -> Option<String> {
        self.domain.non_empty_string(appearance::WALLPAPER)
    }

    fn taskbar(&self) -> bool {
        self.domain
            .get(appearance::TASKBAR)
            .unwrap_or(appearance::TASKBAR_DEFAULT)
    }

    fn indicators(&self) -> Vec<appearance::Indicator> {
        self.domain
            .get::<Vec<String>>(appearance::TASKBAR_INDICATORS)
            .map_or_else(
                || appearance::Indicator::DEFAULT.to_vec(),
                |value| appearance::Indicator::parse_list(&value),
            )
    }

    fn show_indicator(&mut self, indicator: appearance::Indicator, shown: bool) {
        let remaining = self
            .indicators()
            .into_iter()
            .filter(|shown| *shown != indicator)
            .chain(shown.then_some(indicator));
        self.domain.set_value(
            appearance::TASKBAR_INDICATORS,
            appearance::Indicator::to_value(remaining),
        );
    }
}

pub(crate) fn view(appearance: &Appearance) -> impl View {
    column! {
        domain_notice(
            &appearance.domain,
            "settings.appearance.unavailable",
            "settings.appearance.refused",
        );
        section(tr!("settings.appearance.theme"), theme(appearance));
        glass(appearance);
        section(tr!("settings.appearance.desktop"), desktop(appearance));
        section(
            tr!("settings.appearance.indicators.title"),
            indicators(appearance),
        );
        wallpaper_section(appearance);
    }
    .gap(Space::ROOMY)
}

fn theme(appearance: &Appearance) -> impl View {
    let worn = appearance.worn();
    let worn_theme = worn.and_then(|index| appearance.themes.get(index));
    let shown = appearance.shown(worn_theme);
    let wears_material =
        worn_theme.is_some_and(|theme| theme.is_material() && theme.variant() == shown);
    let generated = appearance.material();
    column! {
        background(appearance);
        themes::gallery(&appearance.themes, worn, shown, generated);
        wears_material.then(|| {
            motion::unfold(MATERIAL, material(appearance, generated, shown))
        });
    }
    .gap(Space::NORMAL)
    .fill_width()
}

fn wallpaper_section(appearance: &Appearance) -> Element {
    appearance.wallpapers.section(section(
        tr!("settings.appearance.wallpaper"),
        wallpapers::view(&appearance.wallpapers, appearance.showing().as_deref()),
    ))
}

fn desktop(appearance: &Appearance) -> impl View {
    column! {
        flag_or(
            appearance,
            tr!("settings.appearance.taskbar"),
            appearance::TASKBAR,
            appearance::TASKBAR_DEFAULT,
        );
        choice(
            appearance,
            tr!("settings.appearance.taskbar-position"),
            appearance::TASKBAR_POSITION,
            POSITIONS,
        )
        .dimmed(!appearance.taskbar());
    }
    .gap(Space::SNUG)
}

fn indicator_label(indicator: appearance::Indicator) -> &'static str {
    match indicator {
        appearance::Indicator::Weather => "settings.appearance.indicators.weather",
        appearance::Indicator::Cpu => "settings.appearance.indicators.cpu",
        appearance::Indicator::Memory => "settings.appearance.indicators.memory",
        appearance::Indicator::Gpu => "settings.appearance.indicators.gpu",
        appearance::Indicator::Temperature => "settings.appearance.indicators.temperature",
        appearance::Indicator::Disk => "settings.appearance.indicators.disk",
        appearance::Indicator::Network => "settings.appearance.indicators.network",
        appearance::Indicator::InputMethod => "settings.appearance.indicators.input-method",
        appearance::Indicator::AiUsage => "settings.appearance.indicators.ai-usage",
        appearance::Indicator::Volume => "settings.appearance.indicators.volume",
    }
}

fn indicators(appearance: &Appearance) -> impl View {
    let dimmed = !appearance.taskbar();
    let shown = appearance.indicators();
    column! {
        for indicator in appearance::Indicator::ALL {
            field(
                Label::translated(indicator_label(indicator)),
                switch(shown.contains(&indicator)).on_toggle(
                    move |appearance: &mut Appearance, on: bool| {
                        appearance.show_indicator(indicator, on);
                    },
                ),
            )
            .dimmed(dimmed);
        }
    }
    .gap(Space::SNUG)
}

impl std::fmt::Debug for Appearance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Appearance")
            .field("themes", &self.themes.len())
            .field("wallpapers", &self.wallpapers.count())
            .finish_non_exhaustive()
    }
}
