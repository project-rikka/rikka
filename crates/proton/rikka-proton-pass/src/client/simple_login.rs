use rikka_proton_api::{Page, Paging};

use crate::api::{PendingAlias, PendingAliasPage};
use crate::client::{PREFIX, PassClient};
use crate::error::Result;

impl PassClient {
    pub async fn pending_aliases(&self) -> Result<Vec<PendingAlias>> {
        Ok(self
            .api()
            .get(format!("{PREFIX}/alias_sync/pending"))
            .pages(Paging::since())
            .field("PendingAliases")
            .collect(|page: PendingAliasPage| Page::new(page.aliases).next(page.last_token))
            .await?)
    }
}
