use rikka_proton_api::{Page, Paging};

use crate::api::{MembersEnvelope, ShareMember};
use crate::client::{PAGE_SIZE, PREFIX, PassClient};
use crate::error::Result;
use crate::identifier::ShareId;

impl PassClient {
    pub async fn members(&self, share: &ShareId) -> Result<Vec<ShareMember>> {
        self.paged_members(format!("{PREFIX}/share/{share}/user"))
            .await
    }

    pub async fn remove_member(&self, share: &ShareId, member: &ShareId) -> Result<()> {
        self.api()
            .delete(format!("{PREFIX}/share/{share}/user/{member}"))
            .send_unit()
            .await?;

        Ok(())
    }

    async fn paged_members(&self, path: String) -> Result<Vec<ShareMember>> {
        Ok(self
            .api()
            .get(path)
            .pages(Paging::since().page_size(PAGE_SIZE))
            .collect(|envelope: MembersEnvelope| {
                Page::new(envelope.shares).next(envelope.last_token)
            })
            .await?)
    }
}
