use serde_json::{Value, json};

use crate::account::Account;
use crate::error::Result;
use crate::reauthenticated_request::ReauthenticatedRequest;
use crate::settings::UserSettings;
use crate::settings_change::SettingsChange;

const SETTINGS_PATH: &str = "core/v4/settings";

impl Account {
    pub async fn set_username(&self, username: &str) -> Result<()> {
        self.api()
            .put(format!("{SETTINGS_PATH}/username"))
            .json(&json!({ "Username": username }))
            .send_unit()
            .await?;

        Ok(())
    }

    pub async fn set_locale(&self, locale: &str) -> Result<UserSettings> {
        self.put_setting("locale", json!({ "Locale": locale }))
            .await
    }

    pub fn set_recovery_email(&self, email: impl Into<String>) -> SettingsChange {
        SettingsChange::new(
            self.reauthenticated("email")
                .with_field("Email", email.into()),
        )
    }

    pub fn disable_second_factor(&self) -> SettingsChange {
        SettingsChange::new(self.reauthenticated("2fa"))
    }

    fn reauthenticated(&self, path: &str) -> ReauthenticatedRequest {
        ReauthenticatedRequest::new(self.clone(), format!("{SETTINGS_PATH}/{path}"))
    }

    async fn put_setting(&self, path: &str, body: Value) -> Result<UserSettings> {
        let response: UserSettings = self
            .api()
            .put(format!("{SETTINGS_PATH}/{path}"))
            .json(&body)
            .send_field_or_default("UserSettings")
            .await?;

        Ok(response)
    }
}
