use serde_json::json;

use crate::account::Account;
use crate::error::Result;
use crate::reauthenticated_request::ReauthenticatedRequest;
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
}
