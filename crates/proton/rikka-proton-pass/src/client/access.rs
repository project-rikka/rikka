use crate::api::UserAccess;
use crate::client::{PREFIX, PassClient};
use crate::error::Result;

impl PassClient {
    pub async fn access(&self) -> Result<UserAccess> {
        let envelope: UserAccess = self
            .api()
            .get(format!("{PREFIX}/user/access"))
            .send_field("Access")
            .await?;

        Ok(envelope)
    }
}
