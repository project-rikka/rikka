use std::collections::{BTreeMap, HashSet};

use futures_util::{StreamExt, TryStreamExt, stream};
use rikka_proton_pass::{FolderId, ItemId, NewFolder, PassClient, PassItem, ShareId};

use crate::decrypted_item::DecryptedItem;
use crate::entry::Entry;
use crate::error::{Error, Result};
use crate::folder::Folder;
use crate::limits::FolderAccess;
use crate::location::Location;

const FETCH_CONCURRENCY: usize = 8;

pub async fn folder_access(client: &PassClient) -> Result<FolderAccess> {
    Ok(FolderAccess::from_access(&client.access().await?))
}

pub async fn folders(client: &PassClient, share: &ShareId) -> Result<Vec<Folder>> {
    let folders = client.folders(share).await?;
    Ok(folders.iter().map(Folder::from_pass).collect())
}

pub async fn create_folder(client: &PassClient, parent: &Location, name: &str) -> Result<Folder> {
    let name = named(name)?;
    let folder = match &parent.folder {
        Some(parent) => NewFolder::new(name).with_parent(parent.clone()),
        None => NewFolder::new(name),
    };
    let created = client.create_folder(&parent.share, folder).await?;
    Ok(Folder::from_pass(&created))
}

pub async fn rename_folder(
    client: &PassClient,
    share: &ShareId,
    folder: &FolderId,
    name: &str,
) -> Result<()> {
    client.update_folder(share, folder, named(name)?).await?;
    Ok(())
}

pub async fn move_folder(
    client: &PassClient,
    share: &ShareId,
    folder: &FolderId,
    parent: Option<&FolderId>,
) -> Result<()> {
    client.move_folder(share, folder, parent).await?;
    Ok(())
}

pub async fn delete_folder(client: &PassClient, share: &ShareId, folder: &FolderId) -> Result<()> {
    client.delete_folders(share, [folder.clone()]).await?;
    Ok(())
}

pub async fn move_items(
    client: &PassClient,
    entries: &[Entry],
    to: &Location,
) -> Result<Vec<DecryptedItem>> {
    let mut moving: BTreeMap<ShareId, HashSet<ItemId>> = BTreeMap::new();
    for entry in entries
        .iter()
        .filter(|entry| entry.share != to.share || entry.folder != to.folder)
    {
        moving
            .entry(entry.share.clone())
            .or_default()
            .insert(entry.id.clone());
    }
    let fetched: Vec<Vec<PassItem>> = stream::iter(moving)
        .map(|(share, ids)| {
            let client = client.clone();
            async move { fetch(&client, &share, ids).await }
        })
        .buffered(FETCH_CONCURRENCY)
        .try_collect()
        .await?;
    let (within, across): (Vec<PassItem>, Vec<PassItem>) = fetched
        .into_iter()
        .flatten()
        .partition(|item| item.share_id() == &to.share);

    if !within.is_empty() {
        client
            .move_items_to_folder(&to.share, &within, to.folder.as_ref())
            .await?;
    }
    if across.is_empty() {
        return Ok(Vec::new());
    }
    let arrived = client
        .move_items(&across, &to.share, to.folder.as_ref())
        .await?;
    Ok(DecryptedItem::all(arrived).await)
}

async fn fetch(
    client: &PassClient,
    share: &ShareId,
    ids: HashSet<ItemId>,
) -> Result<Vec<PassItem>> {
    match ids.iter().next() {
        Some(id) if ids.len() == 1 => Ok(vec![client.item(share, id).await?]),
        _ => Ok(client
            .sync_items(share)
            .await?
            .into_iter()
            .filter(|item| ids.contains(item.id()))
            .collect()),
    }
}

fn named(name: &str) -> Result<String> {
    let name = name.trim();
    match name.is_empty() {
        true => Err(Error::NoName),
        false => Ok(name.to_owned()),
    }
}
