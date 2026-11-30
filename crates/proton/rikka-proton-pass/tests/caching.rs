use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rikka_proton_cache::Cache;
use rikka_proton_pass::{EncryptionKey, EncryptionTag, Folder, FolderId, ItemId, PassClient};
use rikka_proton_pgp::SymmetricKey;
use serde_json::json;

use crate::support::{
    ITEM, KeyMaterial, SHARE, login, revision_json, seal_base64, seeded, share_json,
};
use rikka_test_proton::{Request, response};

const ADDED: &str = "item-added";
const FOLDER: &str = "folder-work";
const SUBFOLDER: &str = "folder-projects";

#[tokio::test(flavor = "multi_thread")]
async fn items_sync_from_cache_via_events() {
    let seeds = KeyMaterial::new();
    let offline = Arc::new(AtomicBool::new(false));
    let refusing = Arc::clone(&offline);
    let added = revision_json(
        ADDED,
        1,
        &seal_base64(
            &seeds.item_key,
            login("Added", "hunter3").encode(),
            &EncryptionTag::ItemContent,
        ),
        &seal_base64(
            &seeds.share_key,
            seeds.item_key.as_bytes(),
            &EncryptionTag::ItemKey,
        ),
        None,
    );
    let listed = json!({
        "Code": 1000,
        "Items": {"Total": 1, "LastToken": null, "RevisionsData": [seeds.item(3)]}
    })
    .to_string();
    let shares = json!({"Code": 1000, "Shares": [share_json(SHARE, &seeds.share_key)]}).to_string();
    let events = json!({
        "Code": 1000,
        "Events": {
            "UpdatedItems": [added],
            "DeletedItemIDs": [ITEM],
            "LatestEventID": "event-2",
            "EventsPending": false
        }
    })
    .to_string();

    let fixture = seeded(seeds, move |request: &Request| {
        if refusing.load(Ordering::SeqCst) {
            return Some(response(503, r#"{"Code":503}"#));
        }
        let listing = format!("/pass/v1/share/{SHARE}/item");
        let latest = format!("/pass/v1/share/{SHARE}/event");
        let since = format!("/pass/v1/share/{SHARE}/event/event-1");
        match request.route() {
            ("GET", "/pass/v1/share") => Some(response(200, shares.clone())),
            ("GET", path) if path == listing => Some(response(200, listed.clone())),
            ("GET", path) if path == latest => {
                Some(response(200, r#"{"Code":1000,"EventID":"event-1"}"#))
            }
            ("GET", path) if path == since => Some(response(200, events.clone())),
            _ => None,
        }
    })
    .await;

    let cache = Cache::in_memory(SymmetricKey::generate()).unwrap();
    let client: PassClient = fixture.client.clone().with_cache(cache.clone());
    let share = fixture.share();

    let first = client.sync_items(&share).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id(), &ItemId::from(ITEM));
    client.shares().await.unwrap();
    cache.flush().unwrap();

    let second = client.sync_items(&share).await.unwrap();
    assert_eq!(
        second
            .iter()
            .map(|item| item.id().clone())
            .collect::<Vec<_>>(),
        vec![ItemId::from(ADDED)]
    );
    cache.flush().unwrap();

    offline.store(true, Ordering::SeqCst);
    let offline = PassClient::with_pgp(client.api().clone(), *client.pgp(), fixture.user_keys())
        .with_cache(cache);
    let shares = offline.cached_shares().await.unwrap().unwrap();
    assert_eq!(shares.len(), 1);
    assert!(shares[0].vault().is_some());
    let items = offline.cached_items(&share).await.unwrap().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name(), "Added");
}

fn folder_json(
    id: &str,
    parent: Option<&str>,
    name: &str,
    key: &EncryptionKey,
    under: &EncryptionKey,
) -> serde_json::Value {
    let content = Folder {
        name: name.to_owned(),
    };
    json!({
        "VaultID": "vault-value",
        "FolderID": id,
        "ParentFolderID": parent,
        "KeyRotation": 1,
        "FolderKey": seal_base64(under, key.as_bytes(), &EncryptionTag::FolderKey),
        "ContentFormatVersion": 1,
        "Content": seal_base64(key, content.encode(), &EncryptionTag::FolderContent)
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_open_from_cache_offline() {
    let seeds = KeyMaterial::new();
    let offline = Arc::new(AtomicBool::new(false));
    let refusing = Arc::clone(&offline);
    let work_key = EncryptionKey::generate();
    let projects_key = EncryptionKey::generate();
    let listed = json!({
        "Code": 1000,
        "Folders": {
            "Total": 2,
            "LastToken": null,
            "Folders": [
                folder_json(SUBFOLDER, Some(FOLDER), "Projects", &projects_key, &work_key),
                folder_json(FOLDER, None, "Work", &work_key, &seeds.share_key)
            ]
        }
    })
    .to_string();
    let shares = json!({"Code": 1000, "Shares": [share_json(SHARE, &seeds.share_key)]}).to_string();

    let fixture = seeded(seeds, move |request: &Request| {
        if refusing.load(Ordering::SeqCst) {
            return Some(response(503, r#"{"Code":503}"#));
        }
        let listing = format!("/pass/v1/share/{SHARE}/folder");
        match request.route() {
            ("GET", "/pass/v1/share") => Some(response(200, shares.clone())),
            ("GET", path) if path == listing => Some(response(200, listed.clone())),
            _ => None,
        }
    })
    .await;

    let cache = Cache::in_memory(SymmetricKey::generate()).unwrap();
    let client: PassClient = fixture.client.clone().with_cache(cache.clone());
    let share = fixture.share();
    client.shares().await.unwrap();
    assert_eq!(client.folders(&share).await.unwrap().len(), 2);
    cache.flush().unwrap();

    offline.store(true, Ordering::SeqCst);
    let offline = PassClient::with_pgp(client.api().clone(), *client.pgp(), fixture.user_keys())
        .with_cache(cache);
    let mut folders = offline.cached_folders(&share).await.unwrap().unwrap();
    folders.sort_by(|one, other| one.name().cmp(other.name()));
    let shape: Vec<(&str, Option<&str>)> = folders
        .iter()
        .map(|folder| (folder.name(), folder.parent_id().map(FolderId::as_str)))
        .collect();
    assert_eq!(shape, vec![("Projects", Some(FOLDER)), ("Work", None)]);
}
