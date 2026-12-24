use std::collections::BTreeMap;
use std::path::Path;

use rikka_engine_protocol::messages::{
    self as wire, SetAppearance, SetPermission, SetPreference, to_engine,
};
use rikka_types::Choice;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CookiePolicy {
    AcceptAll,
    #[default]
    RejectThirdParty,
    RejectAll,
}

impl Choice for CookiePolicy {
    const ALL: &'static [CookiePolicy] = &[
        CookiePolicy::RejectThirdParty,
        CookiePolicy::RejectAll,
        CookiePolicy::AcceptAll,
    ];

    fn slug(self) -> &'static str {
        match self {
            CookiePolicy::AcceptAll => "accept-all",
            CookiePolicy::RejectThirdParty => "reject-third-party",
            CookiePolicy::RejectAll => "reject-all",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
}

impl Endpoint {
    pub fn new(host: impl Into<String>, port: u16) -> Endpoint {
        Endpoint {
            host: host.into(),
            port,
        }
    }
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.host.contains(':') {
            true => write!(formatter, "[{}]:{}", self.host, self.port),
            false => write!(formatter, "{}:{}", self.host, self.port),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManualProxy {
    pub http: Option<Endpoint>,
    pub https: Option<Endpoint>,
    pub socks: Option<Endpoint>,
    pub bypass: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Proxy {
    Direct,
    #[default]
    System,
    Detect,
    Script(String),
    Manual(ManualProxy),
}

impl Proxy {
    fn value(&self) -> Value {
        match self {
            Proxy::Direct => json!({ "mode": "direct" }),
            Proxy::System => json!({ "mode": "system" }),
            Proxy::Detect => json!({ "mode": "auto_detect" }),
            Proxy::Script(url) => json!({ "mode": "pac_script", "pac_url": url }),
            Proxy::Manual(manual) => {
                let servers: Vec<String> = [
                    ("http", "http", &manual.http),
                    ("https", "http", &manual.https),
                    ("socks", "socks5", &manual.socks),
                ]
                .into_iter()
                .filter_map(|(carried, scheme, endpoint)| {
                    let endpoint = endpoint.as_ref()?;
                    Some(format!("{carried}={scheme}://{endpoint}"))
                })
                .collect();
                json!({
                    "mode": "fixed_servers",
                    "server": servers.join(";"),
                    "bypass_list": manual.bypass.join(";"),
                })
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DnsOverHttps {
    #[default]
    Off,
    Preferred(String),
    Only(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Autoplay {
    Allowed,
    #[default]
    BlockAudible,
}

impl Choice for Autoplay {
    const ALL: &'static [Autoplay] = &[Autoplay::BlockAudible, Autoplay::Allowed];

    fn slug(self) -> &'static str {
        match self {
            Autoplay::Allowed => "allowed",
            Autoplay::BlockAudible => "block-audible",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionKind {
    Location,
    Camera,
    Microphone,
    Notifications,
}

impl PermissionKind {
    pub const ALL: [PermissionKind; 4] = [
        PermissionKind::Location,
        PermissionKind::Camera,
        PermissionKind::Microphone,
        PermissionKind::Notifications,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            PermissionKind::Location => "geolocation",
            PermissionKind::Camera => "media-stream-camera",
            PermissionKind::Microphone => "media-stream-mic",
            PermissionKind::Notifications => "notifications",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<PermissionKind> {
        PermissionKind::ALL
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionState {
    #[default]
    Ask,
    Allow,
    Block,
}

impl PermissionState {
    pub(crate) fn wire(self) -> wire::Permission {
        match self {
            PermissionState::Ask => wire::Permission::Ask,
            PermissionState::Allow => wire::Permission::Allow,
            PermissionState::Block => wire::Permission::Block,
        }
    }
}

const DEVICE_CHOOSERS: [&str; 4] = ["bluetooth-guard", "hid-guard", "serial-guard", "usb-guard"];

#[must_use]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preferences {
    values: BTreeMap<String, Value>,
    permissions: BTreeMap<String, PermissionState>,
    dark: Option<bool>,
}

impl Preferences {
    pub fn new() -> Preferences {
        Preferences::default()
    }

    pub(crate) fn base() -> Preferences {
        let settings = [
            ("alternate_error_pages.enabled", json!(false)),
            ("download.prompt_for_download", json!(false)),
            ("search.suggest_enabled", json!(false)),
            ("translate.enabled", json!(false)),
        ]
        .into_iter()
        .fold(Preferences::new(), |preferences, (name, value)| {
            preferences.set(name, value)
        });
        DEVICE_CHOOSERS
            .into_iter()
            .fold(settings, |preferences, chooser| {
                preferences.default_setting(chooser, PermissionState::Block)
            })
    }

    pub(crate) fn over(mut self, under: Preferences) -> Preferences {
        for (name, value) in under.values {
            self.values.entry(name).or_insert(value);
        }
        for (name, state) in under.permissions {
            self.permissions.entry(name).or_insert(state);
        }
        self.dark = self.dark.or(under.dark);
        self
    }

    pub fn set(mut self, name: impl Into<String>, value: impl Into<Value>) -> Preferences {
        self.values.insert(name.into(), value.into());
        self
    }

    pub fn cookies(self, policy: CookiePolicy) -> Preferences {
        let (third_party, all) = match policy {
            CookiePolicy::AcceptAll => (0, PermissionState::Allow),
            CookiePolicy::RejectThirdParty => (1, PermissionState::Allow),
            CookiePolicy::RejectAll => (1, PermissionState::Block),
        };
        self.set("profile.cookie_controls_mode", third_party)
            .default_setting("cookies", all)
    }

    pub fn https_only(self, enabled: bool) -> Preferences {
        self.set("https_only_mode_enabled", enabled)
    }

    pub fn proxy(self, proxy: &Proxy) -> Preferences {
        let value = proxy.value();
        self.set("proxy", value)
    }

    pub fn dns_over_https(self, mode: &DnsOverHttps) -> Preferences {
        let (mode, template) = match mode {
            DnsOverHttps::Off => ("off", ""),
            DnsOverHttps::Preferred(template) => ("automatic", template.as_str()),
            DnsOverHttps::Only(template) => ("secure", template.as_str()),
        };
        self.set("dns_over_https.mode", mode)
            .set("dns_over_https.templates", template)
    }

    pub fn spellcheck<S: AsRef<str>>(
        self,
        enabled: bool,
        dictionaries: impl IntoIterator<Item = S>,
    ) -> Preferences {
        let dictionaries: Vec<Value> = dictionaries
            .into_iter()
            .map(|dictionary| dictionary.as_ref().into())
            .collect();
        self.set("browser.enable_spellchecking", enabled)
            .set("spellcheck.dictionaries", dictionaries)
    }

    pub fn autoplay(self, autoplay: Autoplay) -> Preferences {
        self.set("media.block_autoplay", autoplay == Autoplay::BlockAudible)
    }

    pub fn dark(mut self, dark: bool) -> Preferences {
        self.dark = Some(dark);
        self
    }

    pub fn page_languages<S: AsRef<str>>(
        self,
        languages: impl IntoIterator<Item = S>,
    ) -> Preferences {
        let languages: Vec<String> = languages
            .into_iter()
            .map(|language| language.as_ref().to_owned())
            .collect();
        self.set("intl.selected_languages", languages.join(","))
    }

    pub fn download_folder(self, folder: &Path) -> Preferences {
        self.set(
            "download.default_directory",
            folder.to_string_lossy().into_owned(),
        )
    }

    pub fn permission_default(self, kind: PermissionKind, state: PermissionState) -> Preferences {
        self.default_setting(kind.name(), state)
    }

    fn default_setting(mut self, name: &str, state: PermissionState) -> Preferences {
        self.permissions.insert(name.to_owned(), state);
        self
    }

    pub(crate) fn messages(&self) -> impl Iterator<Item = to_engine::Message> + '_ {
        let values = self.values.iter().map(|(name, value)| {
            to_engine::Message::SetPreference(SetPreference {
                name: name.clone(),
                value: value.to_string(),
            })
        });
        let permissions = self.permissions.iter().map(|(name, state)| {
            to_engine::Message::SetPermission(SetPermission {
                name: name.clone(),
                origin: String::new(),
                permission: state.wire().into(),
                incognito: false,
            })
        });
        let appearance = self
            .dark
            .map(|dark| to_engine::Message::SetAppearance(SetAppearance { dark }));
        values.chain(permissions).chain(appearance)
    }
}
