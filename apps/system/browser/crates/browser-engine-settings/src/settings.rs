use rikka_types::Choice;
use rikka_web::{
    Autoplay, CookiePolicy, DnsOverHttps, PermissionKind, PermissionState, Preferences, Proxy,
    UserContent, UserStyle,
};
use serde::{Deserialize, Serialize};

pub const USER_STYLE: &str = "rikka-user-style";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorScheme {
    Light,
    Dark,
    #[default]
    System,
}

impl Choice for ColorScheme {
    const ALL: &'static [ColorScheme] =
        &[ColorScheme::System, ColorScheme::Light, ColorScheme::Dark];

    fn slug(self) -> &'static str {
        match self {
            ColorScheme::Light => "light",
            ColorScheme::Dark => "dark",
            ColorScheme::System => "system",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineSettings {
    pub cookies: CookiePolicy,
    pub dns_over_https: DnsOverHttps,
    pub proxy: Proxy,
    pub page_languages: Vec<String>,
    pub autoplay: Autoplay,
    pub color_scheme: ColorScheme,
    pub spellcheck: Spellcheck,
    pub user_style: String,
    pub blocked_permissions: Vec<PermissionKind>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spellcheck {
    pub enabled: bool,
    pub dictionaries: Vec<String>,
}

impl Default for Spellcheck {
    fn default() -> Spellcheck {
        Spellcheck {
            enabled: true,
            dictionaries: Vec::new(),
        }
    }
}

impl EngineSettings {
    pub fn preferences(&self, interface: &str, system_dark: bool) -> Preferences {
        let interface = [interface.to_owned()];
        let languages = match self.page_languages.is_empty() {
            true => &interface[..],
            false => &self.page_languages,
        };
        let dictionaries = match self.spellcheck.dictionaries.is_empty() {
            true => languages,
            false => &self.spellcheck.dictionaries,
        };
        let dark = match self.color_scheme {
            ColorScheme::Light => false,
            ColorScheme::Dark => true,
            ColorScheme::System => system_dark,
        };
        let preferences = Preferences::new()
            .cookies(self.cookies)
            .dns_over_https(&self.dns_over_https)
            .proxy(&self.proxy)
            .autoplay(self.autoplay)
            .dark(dark)
            .page_languages(languages)
            .spellcheck(self.spellcheck.enabled, dictionaries);
        PermissionKind::ALL
            .into_iter()
            .fold(preferences, |preferences, kind| {
                preferences.permission_default(kind, self.permission_default(kind))
            })
    }

    #[must_use]
    pub fn permission_default(&self, kind: PermissionKind) -> PermissionState {
        match self.blocked_permissions.contains(&kind) {
            true => PermissionState::Block,
            false => PermissionState::Ask,
        }
    }

    pub fn block_permission(&mut self, kind: PermissionKind, blocked: bool) {
        self.blocked_permissions.retain(|other| *other != kind);
        if blocked {
            self.blocked_permissions.push(kind);
        }
    }

    pub fn dress(&self, content: UserContent) -> UserContent {
        let source = self.user_style.trim();
        match source.is_empty() {
            true => content.without(USER_STYLE),
            false => content.style(UserStyle::new(USER_STYLE, source)),
        }
    }
}
