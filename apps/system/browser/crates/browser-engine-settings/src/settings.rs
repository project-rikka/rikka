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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineSettings {
    pub block_ads: bool,
    pub unblocked_sites: Vec<String>,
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

impl Default for EngineSettings {
    fn default() -> EngineSettings {
        EngineSettings {
            block_ads: true,
            unblocked_sites: Vec::new(),
            cookies: CookiePolicy::default(),
            dns_over_https: DnsOverHttps::default(),
            proxy: Proxy::default(),
            page_languages: Vec::new(),
            autoplay: Autoplay::default(),
            color_scheme: ColorScheme::default(),
            spellcheck: Spellcheck::default(),
            user_style: String::new(),
            blocked_permissions: Vec::new(),
        }
    }
}

impl EngineSettings {
    #[must_use]
    pub fn languages(&self, interface: &str) -> Vec<String> {
        match self.page_languages.is_empty() {
            true => vec![interface.to_owned()],
            false => self.page_languages.clone(),
        }
    }

    pub fn preferences(&self, interface: &str, system_dark: bool) -> Preferences {
        let languages = &self.languages(interface);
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
