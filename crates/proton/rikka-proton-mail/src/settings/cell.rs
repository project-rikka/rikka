use rikka_sync::Mutex;

use crate::settings::mail_settings::MailSettings;

#[derive(Debug, Default)]
pub(crate) struct SettingsCell {
    current: Mutex<Option<MailSettings>>,
}

impl SettingsCell {
    pub(crate) fn get(&self) -> Option<MailSettings> {
        self.current.lock().clone()
    }

    pub(crate) fn set(&self, settings: &MailSettings) {
        *self.current.lock() = Some(settings.clone());
    }
}
