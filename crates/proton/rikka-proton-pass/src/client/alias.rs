use crate::ItemRevision;
use crate::api::{AliasOptions, CreateAliasRequest};
use crate::client::item::decrypt_revision;
use crate::client::{PREFIX, PassClient};
use crate::crypto::RotatedKey;
use crate::error::Result;
use crate::identifier::ShareId;
use crate::new_alias::NewAlias;
use crate::pass_item::PassItem;

impl PassClient {
    pub async fn alias_options(&self, share: &ShareId) -> Result<AliasOptions> {
        let envelope: AliasOptions = self
            .api()
            .get(format!("{PREFIX}/share/{share}/alias/options"))
            .send_field("Options")
            .await?;

        Ok(envelope)
    }

    pub async fn create_alias(&self, share: &ShareId, alias: NewAlias) -> Result<PassItem> {
        let NewAlias {
            prefix,
            signed_suffix,
            mailboxes,
            name,
            item,
        } = alias;

        let parent: RotatedKey = match &item.folder {
            Some(folder) => self.folder_key(share, folder).await?.into(),
            None => self.latest_share_key(share).await?.into(),
        };
        let request = CreateAliasRequest {
            prefix,
            signed_suffix,
            mailbox_ids: mailboxes,
            alias_name: name,
            item: crate::crypto::item::create_request(&parent, &item)?,
        };

        let envelope: ItemRevision = self
            .api()
            .post(format!("{PREFIX}/share/{share}/alias/custom"))
            .json(&request)
            .send_field("Item")
            .await?;

        decrypt_revision(share, &parent.key, envelope)
    }
}
