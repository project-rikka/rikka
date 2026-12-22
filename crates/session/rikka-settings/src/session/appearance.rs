use rikka_types::Choice;

use crate::key::Key;
use crate::role::Role;
use crate::schema::Schema;
use crate::value::Value;

pub const DOMAIN: &str = "rikka.appearance";

pub const THEME: &str = "theme";

pub const ACCENT: &str = "accent";

pub const THEME_PREVIEW: &str = "theme-preview";

pub const THEME_REVISION: &str = "theme-revision";

pub const THEME_KEYS: [&str; 4] = [THEME, ACCENT, THEME_PREVIEW, THEME_REVISION];

pub const WALLPAPER: &str = "wallpaper";

pub const TASKBAR: &str = "taskbar";

pub const TASKBAR_POSITION: &str = "taskbar-position";

pub const TASKBAR_INDICATORS: &str = "taskbar-indicators";

pub const ICON_THEME: &str = "icon-theme";

pub const MATERIAL_SOURCE: &str = "material-source";

pub const MATERIAL_STYLE: &str = "material-style";

pub const MATERIAL_CONTRAST: &str = "material-contrast";

pub const BACKGROUND: &str = "background";

pub const OPACITY: &str = "opacity";

pub const BLUR: &str = "blur";

pub const BLUR_RADIUS: &str = "blur-radius";

pub const SHADOWS: &str = "shadows";

pub const SHADOW_SOFTNESS: &str = "shadow-softness";

pub const SHADOW_SPREAD: &str = "shadow-spread";

pub const SHADOW_OFFSET_X: &str = "shadow-offset-x";

pub const SHADOW_OFFSET_Y: &str = "shadow-offset-y";

pub const SHADOW_COLOR: &str = "shadow-color";

pub const SHADOW_OPACITY: &str = "shadow-opacity";

pub const SHADOW_UNFOCUSED_OPACITY: &str = "shadow-unfocused-opacity";

pub const UNSET: &str = "";

pub const TASKBAR_DEFAULT: bool = true;

pub const TASKBAR_TOP: &str = "top";

pub const TASKBAR_BOTTOM: &str = "bottom";

pub const TASKBAR_LEFT: &str = "left";

pub const TASKBAR_RIGHT: &str = "right";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TaskbarPosition {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl Choice for TaskbarPosition {
    const ALL: &'static [TaskbarPosition] = &[
        TaskbarPosition::Top,
        TaskbarPosition::Bottom,
        TaskbarPosition::Left,
        TaskbarPosition::Right,
    ];

    fn slug(self) -> &'static str {
        match self {
            TaskbarPosition::Top => TASKBAR_TOP,
            TaskbarPosition::Bottom => TASKBAR_BOTTOM,
            TaskbarPosition::Left => TASKBAR_LEFT,
            TaskbarPosition::Right => TASKBAR_RIGHT,
        }
    }
}

pub const INDICATOR_WEATHER: &str = "weather";

pub const INDICATOR_CPU: &str = "cpu";

pub const INDICATOR_MEMORY: &str = "memory";

pub const INDICATOR_GPU: &str = "gpu";

pub const INDICATOR_TEMPERATURE: &str = "temperature";

pub const INDICATOR_DISK: &str = "disk";

pub const INDICATOR_NETWORK: &str = "network";

pub const INDICATOR_INPUT_METHOD: &str = "input-method";

pub const INDICATOR_AI_USAGE: &str = "ai-usage";

pub const INDICATOR_VOLUME: &str = "volume";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Indicator {
    Weather,
    Cpu,
    Memory,
    Gpu,
    Temperature,
    Disk,
    Network,
    InputMethod,
    AiUsage,
    Volume,
}

impl Indicator {
    pub const ALL: [Indicator; 10] = [
        Indicator::Weather,
        Indicator::Cpu,
        Indicator::Memory,
        Indicator::Gpu,
        Indicator::Temperature,
        Indicator::Disk,
        Indicator::Network,
        Indicator::InputMethod,
        Indicator::AiUsage,
        Indicator::Volume,
    ];

    pub const DEFAULT: [Indicator; 2] = [Indicator::InputMethod, Indicator::AiUsage];

    #[must_use]
    pub fn parse(text: &str) -> Option<Indicator> {
        Indicator::ALL
            .into_iter()
            .find(|indicator| indicator.slug() == text)
    }

    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Indicator::Weather => INDICATOR_WEATHER,
            Indicator::Cpu => INDICATOR_CPU,
            Indicator::Memory => INDICATOR_MEMORY,
            Indicator::Gpu => INDICATOR_GPU,
            Indicator::Temperature => INDICATOR_TEMPERATURE,
            Indicator::Disk => INDICATOR_DISK,
            Indicator::Network => INDICATOR_NETWORK,
            Indicator::InputMethod => INDICATOR_INPUT_METHOD,
            Indicator::AiUsage => INDICATOR_AI_USAGE,
            Indicator::Volume => INDICATOR_VOLUME,
        }
    }

    #[must_use]
    pub fn parse_list<S: AsRef<str>>(names: &[S]) -> Vec<Indicator> {
        Indicator::ALL
            .into_iter()
            .filter(|indicator| {
                names
                    .iter()
                    .any(|slug| Indicator::parse(slug.as_ref()) == Some(*indicator))
            })
            .collect()
    }

    #[must_use]
    pub fn to_value(indicators: impl IntoIterator<Item = Indicator>) -> Value {
        let indicators: Vec<Indicator> = indicators.into_iter().collect();
        Value::List(
            Indicator::ALL
                .into_iter()
                .filter(|indicator| indicators.contains(indicator))
                .map(|indicator| Value::String(indicator.slug().to_owned()))
                .collect(),
        )
    }
}

pub const MATERIAL_KEYS: [&str; 3] = [MATERIAL_SOURCE, MATERIAL_STYLE, MATERIAL_CONTRAST];

pub const MATERIAL_STYLE_DEFAULT: &str = "tonal-spot";

pub const MATERIAL_CONTRAST_DEFAULT: f64 = 0.0;

pub const GLASS_KEYS: [&str; 4] = [BACKGROUND, OPACITY, BLUR, BLUR_RADIUS];

pub const BACKGROUND_SOLID: &str = "solid";

pub const BACKGROUND_GLASS: &str = "glass";

pub const BACKGROUND_LIQUID: &str = "liquid";

pub const BACKGROUND_MICA: &str = "mica";

pub const BACKGROUND_MICA_ALT: &str = "mica-alt";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Background {
    #[default]
    Solid,
    Glass,
    Liquid,
    Mica,
    MicaAlt,
}

impl Choice for Background {
    const ALL: &'static [Background] = &[
        Background::Solid,
        Background::Glass,
        Background::Liquid,
        Background::Mica,
        Background::MicaAlt,
    ];

    fn slug(self) -> &'static str {
        match self {
            Background::Solid => BACKGROUND_SOLID,
            Background::Glass => BACKGROUND_GLASS,
            Background::Liquid => BACKGROUND_LIQUID,
            Background::Mica => BACKGROUND_MICA,
            Background::MicaAlt => BACKGROUND_MICA_ALT,
        }
    }
}

pub const OPACITY_DEFAULT: f64 = 1.0;

pub const BLUR_DEFAULT: bool = true;

pub const BLUR_RADIUS_DEFAULT: f64 = 32.0;

pub const BLUR_RADIUS_MAX: f64 = 128.0;

pub const SHADOW_KEYS: [&str; 8] = [
    SHADOWS,
    SHADOW_SOFTNESS,
    SHADOW_SPREAD,
    SHADOW_OFFSET_X,
    SHADOW_OFFSET_Y,
    SHADOW_COLOR,
    SHADOW_OPACITY,
    SHADOW_UNFOCUSED_OPACITY,
];

pub const SHADOWS_DEFAULT: bool = false;

pub const SHADOW_SOFTNESS_DEFAULT: f64 = 30.0;

pub const SHADOW_SOFTNESS_MAX: f64 = 128.0;

pub const SHADOW_SPREAD_DEFAULT: f64 = 4.0;

pub const SHADOW_SPREAD_MIN: f64 = -32.0;

pub const SHADOW_SPREAD_MAX: f64 = 64.0;

pub const SHADOW_OFFSET_X_DEFAULT: f64 = 0.0;

pub const SHADOW_OFFSET_Y_DEFAULT: f64 = 6.0;

pub const SHADOW_OFFSET_MAX: f64 = 64.0;

pub const SHADOW_COLOR_DEFAULT: &str = "#000000";

pub const SHADOW_OPACITY_DEFAULT: f64 = 0.45;

pub const SHADOW_UNFOCUSED_OPACITY_DEFAULT: f64 = 0.25;

pub const ICON_THEME_DEFAULT: &str = "Adwaita";

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("Desktop appearance")
        .key(Key::string(THEME, UNSET).summary("Theme ID; empty for the default theme"))
        .key(Key::string(ACCENT, UNSET).summary(
            "Accent color override: empty, a preset (blue, teal, green, yellow, orange, red, pink, purple, slate) or `#rrggbb`",
        ))
        .key(
            Key::string(THEME_PREVIEW, UNSET)
                .summary("Theme being previewed, as theme TOML")
                .role(Role::State),
        )
        .key(
            Key::int(THEME_REVISION, 0)
                .summary("Revision of the theme files; a change makes apps reload the theme")
                .role(Role::State),
        )
        .key(Key::string(WALLPAPER, UNSET).summary(
            "Wallpaper name in the library; empty for the theme wallpaper",
        ))
        .key(
            Key::bool(TASKBAR, TASKBAR_DEFAULT)
                .summary("Whether the taskbar is shown on all displays"),
        )
        .key(
            Key::choice::<TaskbarPosition>(TASKBAR_POSITION)
                .summary("Taskbar position: top, bottom, left or right"),
        )
        .key(
            Key::list(
                TASKBAR_INDICATORS,
                Indicator::DEFAULT.map(|indicator| Value::String(indicator.slug().to_owned())),
            )
            .summary(
                "Taskbar indicators to show, by name; `volume` shows the level next to the speaker icon",
            ),
        )
        .key(
            Key::string(MATERIAL_SOURCE, UNSET)
                .summary("Source color of a dynamic theme, as `#rrggbb`"),
        )
        .key(
            Key::string(MATERIAL_STYLE, MATERIAL_STYLE_DEFAULT)
                .summary("Material You scheme of a dynamic theme"),
        )
        .key(
            Key::float(MATERIAL_CONTRAST, MATERIAL_CONTRAST_DEFAULT)
                .range(-1.0..=1.0)
                .summary("Contrast of a dynamic theme: -1 lowest, 0 standard, 1 highest"),
        )
        .key(
            Key::string(ICON_THEME, ICON_THEME_DEFAULT)
                .summary("Icon theme for application icons"),
        )
        .key(
            Key::choice::<Background>(BACKGROUND).summary(
                "Surface background: solid color, glass, liquid glass, Mica or Mica Alt",
            ),
        )
        .key(
            Key::float(OPACITY, OPACITY_DEFAULT)
                .range(0.0..=1.0)
                .summary("Opacity of a surface's background, from 0 to 1"),
        )
        .key(
            Key::bool(BLUR, BLUR_DEFAULT)
                .summary("Whether to blur the background behind translucent surfaces"),
        )
        .key(
            Key::float(BLUR_RADIUS, BLUR_RADIUS_DEFAULT)
                .range(0.0..=BLUR_RADIUS_MAX)
                .summary("Blur radius, in logical pixels"),
        )
        .key(Key::bool(SHADOWS, SHADOWS_DEFAULT).summary(
            "Whether windows, the taskbar, panels, widgets and popups cast drop shadows",
        ))
        .key(
            Key::float(SHADOW_SOFTNESS, SHADOW_SOFTNESS_DEFAULT)
                .range(0.0..=SHADOW_SOFTNESS_MAX)
                .summary("Shadow blur radius, in logical pixels"),
        )
        .key(
            Key::float(SHADOW_SPREAD, SHADOW_SPREAD_DEFAULT)
                .range(SHADOW_SPREAD_MIN..=SHADOW_SPREAD_MAX)
                .summary("Shadow spread before blurring, in logical pixels"),
        )
        .key(
            Key::float(SHADOW_OFFSET_X, SHADOW_OFFSET_X_DEFAULT)
                .range(-SHADOW_OFFSET_MAX..=SHADOW_OFFSET_MAX)
                .summary("Horizontal shadow offset, in logical pixels"),
        )
        .key(
            Key::float(SHADOW_OFFSET_Y, SHADOW_OFFSET_Y_DEFAULT)
                .range(-SHADOW_OFFSET_MAX..=SHADOW_OFFSET_MAX)
                .summary("Vertical shadow offset, in logical pixels"),
        )
        .key(
            Key::string(SHADOW_COLOR, SHADOW_COLOR_DEFAULT)
                .summary("Shadow color, as `#rrggbb`"),
        )
        .key(
            Key::float(SHADOW_OPACITY, SHADOW_OPACITY_DEFAULT)
                .range(0.0..=1.0)
                .summary("Shadow opacity, except for unfocused windows"),
        )
        .key(
            Key::float(SHADOW_UNFOCUSED_OPACITY, SHADOW_UNFOCUSED_OPACITY_DEFAULT)
                .range(0.0..=1.0)
                .summary("Shadow opacity of unfocused windows"),
        )
}
