use rikka_proton_account::AddressId;

use crate::api::{BreachSummary, EmailBreaches, MonitoredEmail};
use crate::client::{PREFIX, PassClient};
use crate::error::Result;
use crate::identifier::CustomEmailId;

impl PassClient {
    pub async fn breaches(&self) -> Result<BreachSummary> {
        Ok(self
            .api()
            .get(format!("{PREFIX}/breach"))
            .send_field("Breaches")
            .await?)
    }

    pub async fn custom_emails(&self) -> Result<Vec<MonitoredEmail>> {
        let emails: Option<Vec<MonitoredEmail>> = self
            .api()
            .get(format!("{PREFIX}/breach/custom_email"))
            .send_field_at(&["Emails", "CustomEmails"])
            .await?;

        Ok(emails.unwrap_or_default())
    }

    pub async fn address_breaches(&self, address: &AddressId) -> Result<EmailBreaches> {
        self.email_breaches(format!("{PREFIX}/breach/address/{address}/breaches"))
            .await
    }

    pub async fn custom_email_breaches(&self, email: &CustomEmailId) -> Result<EmailBreaches> {
        self.email_breaches(format!("{PREFIX}/breach/custom_email/{email}/breaches"))
            .await
    }

    async fn email_breaches(&self, path: String) -> Result<EmailBreaches> {
        let envelope: EmailBreaches = self.api().get(path).send_field("Breaches").await?;

        Ok(envelope)
    }
}
