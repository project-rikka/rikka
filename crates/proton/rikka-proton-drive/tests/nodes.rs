use rikka_proton_drive::{Error, ShareId};
use rikka_test_proton_drive::{Corruption, DummyDrive, FILE_NAME, FOLDER_NAME, Shape, lookup_hash};

#[tokio::test(flavor = "multi_thread")]
async fn root_children_open_with_node_key() {
    let drive = DummyDrive::with_shape(Shape::new()).await;
    let client = drive.client().await;
    let share = client.open_share(&ShareId::from("share")).await.unwrap();
    let root = client.root(&share).await.unwrap();

    let children = client.children(share.volume_id(), &root).await.unwrap();
    assert_eq!(children.len(), 2);

    let folder = children[0].as_folder().unwrap();
    assert_eq!(folder.name(), FOLDER_NAME);
    assert_eq!(
        folder.link().hash(),
        Some(lookup_hash(drive.root_hash(), FOLDER_NAME).as_str())
    );
    assert!(folder.keys().hash_key().is_some());
    assert!(folder.signatures().all_valid());

    let file = children[1].as_file().unwrap();
    assert_eq!(file.name(), FILE_NAME);
    assert_eq!(file.media_type(), "text/plain");
    assert_eq!(
        file.content_key().unwrap().as_bytes(),
        drive.content().as_bytes()
    );
    assert_eq!(
        file.attributes()
            .and_then(rikka_proton_drive::ExtendedAttributes::size),
        Some(41)
    );
    assert_eq!(file.revision_id().unwrap().as_str(), "revision");
}

#[tokio::test(flavor = "multi_thread")]
async fn rejects_mismatched_passphrase_signature() {
    let drive = DummyDrive::with_shape(Shape::new().corrupted(Corruption::Passphrase)).await;
    let client = drive.client().await;
    let share = client.open_share(&ShareId::from("share")).await.unwrap();
    let root = client.root(&share).await.unwrap();

    let refused = client.children(share.volume_id(), &root).await.unwrap_err();

    assert!(
        matches!(refused, Error::Signature { field, .. } if field == "node passphrase"),
        "{refused}"
    );
}
