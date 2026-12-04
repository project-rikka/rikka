use crate::api::Organization;
use crate::client::{PREFIX, PassClient};
use crate::error::Result;

impl PassClient {
    pub async fn organization(&self) -> Result<Option<Organization>> {
        let envelope: Option<Organization> = self
            .api()
            .get(format!("{PREFIX}/organization"))
            .send_field_or_default("Organization")
            .await?;

        Ok(envelope)
    }
}
