use rikka_proton_account::AddressId;

use crate::client::KeyTransparency;
use crate::error::Result;
use crate::failure::Failure;
use crate::identifier::Identifier;
use crate::routes;
use crate::state::PendingKeyList;

impl KeyTransparency {
    pub async fn record_published(
        &self,
        address_id: &AddressId,
        email: &str,
        previous_revision: Option<u32>,
        data: &str,
    ) -> Result<()> {
        self.ensure_available().await?;
        let created_at = self.now();
        let identifier = Identifier::address(email)?;
        let revisions =
            routes::signed_key_lists(self.api(), previous_revision.unwrap_or(0), &identifier)
                .await?;
        let published = revisions
            .iter()
            .find(|list| list.data() == Some(data) && list.revision() != 0)
            .ok_or(Failure::PublishedKeyListNotFound)?;
        let expected = published
            .expected_min_epoch_id()
            .ok_or(Failure::PublishedKeyListNotFound)?;
        self.add_pending(
            PendingKeyList::new(created_at, email, data, published.revision(), expected)
                .with_address(address_id.clone()),
        );
        Ok(())
    }
}
