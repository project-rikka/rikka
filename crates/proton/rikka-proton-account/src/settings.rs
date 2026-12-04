use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::fido2::RegisteredKey;
use crate::password_mode::PasswordMode;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<RecoverySetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    phone: Option<RecoverySetting>,
    #[serde(default)]
    password: PasswordSettings,
    #[serde(rename = "2FA", default, skip_serializing_if = "Option::is_none")]
    second_factor: Option<SecondFactorSettings>,
    #[serde(default)]
    news: i32,
    #[serde(default)]
    locale: String,
    #[serde(default)]
    log_auth: i32,
    #[serde(default)]
    density: i32,
    #[serde(default)]
    week_start: i32,
    #[serde(default)]
    date_format: i32,
    #[serde(default)]
    time_format: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    early_access: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    device_recovery: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    telemetry: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    crash_reports: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    session_account_recovery: bool,
    #[serde(default)]
    flags: SettingsFlags,
}

impl UserSettings {
    #[must_use]
    pub fn email(&self) -> Option<&RecoverySetting> {
        self.email.as_ref()
    }

    #[must_use]
    pub fn phone(&self) -> Option<&RecoverySetting> {
        self.phone.as_ref()
    }

    #[must_use]
    pub fn password(&self) -> &PasswordSettings {
        &self.password
    }

    #[must_use]
    pub fn second_factor(&self) -> Option<&SecondFactorSettings> {
        self.second_factor.as_ref()
    }

    #[must_use]
    pub fn news(&self) -> i32 {
        self.news
    }

    #[must_use]
    pub fn locale(&self) -> &str {
        &self.locale
    }

    #[must_use]
    pub fn density(&self) -> i32 {
        self.density
    }

    #[must_use]
    pub fn week_start(&self) -> i32 {
        self.week_start
    }

    #[must_use]
    pub fn date_format(&self) -> i32 {
        self.date_format
    }

    #[must_use]
    pub fn time_format(&self) -> i32 {
        self.time_format
    }

    #[must_use]
    pub fn flags(&self) -> &SettingsFlags {
        &self.flags
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SettingsFlags {
    #[serde(default)]
    welcomed: i32,
    #[serde(rename = "SupportPgpV6Keys", default)]
    supports_v6_keys: i32,
    #[serde(default)]
    edm_opt_out: i32,
    #[serde(default)]
    password_reminder_opt_out: i32,
    #[serde(default)]
    fido2_credentials_pin_opt_in: i32,
}

impl SettingsFlags {
    #[must_use]
    pub fn supports_v6_keys(&self) -> bool {
        self.supports_v6_keys != 0
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RecoverySetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    #[serde(default)]
    status: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    notify: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    reset: bool,
}

impl RecoverySetting {
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    #[must_use]
    pub fn status(&self) -> i32 {
        self.status
    }

    #[must_use]
    pub fn notifies(&self) -> bool {
        self.notify
    }

    #[must_use]
    pub fn resets(&self) -> bool {
        self.reset
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PasswordSettings {
    #[serde(default)]
    mode: PasswordMode,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    expiration_time: Option<Timestamp>,
}

impl PasswordSettings {
    #[must_use]
    pub fn mode(&self) -> PasswordMode {
        self.mode
    }

    #[must_use]
    pub fn expiration_time(&self) -> Option<Timestamp> {
        self.expiration_time
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SecondFactorSettings {
    #[serde(default)]
    enabled: i32,
    #[serde(default)]
    allowed: i32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    expiration_time: Option<Timestamp>,
    #[serde(default)]
    registered_keys: Vec<RegisteredKey>,
}

impl SecondFactorSettings {
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled != 0
    }

    #[must_use]
    pub fn enabled(&self) -> i32 {
        self.enabled
    }

    #[must_use]
    pub fn allowed(&self) -> i32 {
        self.allowed
    }

    #[must_use]
    pub fn expiration_time(&self) -> Option<Timestamp> {
        self.expiration_time
    }

    #[must_use]
    pub fn registered_keys(&self) -> &[RegisteredKey] {
        &self.registered_keys
    }
}
