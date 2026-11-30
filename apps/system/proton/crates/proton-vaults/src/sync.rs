use futures_util::future::join_all;
use rikka_proton_pass::{PassClient, ShareId};

use crate::decrypted_item::DecryptedItem;
use crate::error::Result;
use crate::folder::Folder;
use crate::store::Vault;

#[derive(Debug, Default)]
pub struct Recalled {
    pub vaults: Vec<Vault>,
    pub lists: Vec<(ShareId, Vec<DecryptedItem>)>,
    pub folders: Vec<(ShareId, Vec<Folder>)>,
}

pub async fn sync_items(client: &PassClient, share: &ShareId) -> Result<Vec<DecryptedItem>> {
    let items = client.sync_items(share).await?;
    Ok(DecryptedItem::all(items).await)
}

pub async fn load_cached(client: &PassClient) -> Result<Option<Recalled>> {
    let Some(shares) = client.cached_shares().await? else {
        return Ok(None);
    };
    let vaults: Vec<Vault> = shares.iter().filter_map(Vault::from_share).collect();
    let listing = vaults.iter().map(|vault| async move {
        let items = client.cached_items(&vault.share).await?;
        let folders = client.cached_folders(&vault.share).await?;
        let items = match items {
            Some(items) => Some((vault.share.clone(), DecryptedItem::all(items).await)),
            None => None,
        };
        let folders = folders.map(|folders| {
            (
                vault.share.clone(),
                folders.iter().map(Folder::from_pass).collect(),
            )
        });
        Ok::<_, crate::error::Error>((items, folders))
    });
    let (mut lists, mut folders) = (Vec::new(), Vec::new());
    for listed in join_all(listing).await {
        let (items, filed) = listed?;
        lists.extend(items);
        folders.extend(filed);
    }

    Ok(Some(Recalled {
        vaults,
        lists,
        folders,
    }))
}
