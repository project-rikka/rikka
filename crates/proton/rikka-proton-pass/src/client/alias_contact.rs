use crate::api::AliasContact;
use crate::client::{PREFIX, PassClient};
use crate::error::Result;
use crate::identifier::{ItemId, ShareId};

impl PassClient {
    pub async fn alias_contact(
        &self,
        share: &ShareId,
        item: &ItemId,
        contact: i64,
    ) -> Result<AliasContact> {
        let envelope: AliasContact = self
            .api()
            .get(format!(
                "{PREFIX}/share/{share}/alias/{item}/contact/{contact}"
            ))
            .send_field("Contact")
            .await?;

        Ok(envelope)
    }
}
