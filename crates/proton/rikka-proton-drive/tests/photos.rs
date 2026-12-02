use rikka_proton_drive::{LinkId, VolumeId};

use rikka_test_proton_drive::{
    ALBUM, CONTENT, COPIED, DUPLICATE, DummyDrive, ELSEWHERE, SHOT, SHOT_BURST, SHOT_MOTION, Shape,
    lookup_hash, sha1_hex,
};

const COPY: &str = "POST /drive/volumes/elsewhere/links/shot/copy";

#[tokio::test(flavor = "multi_thread")]
async fn duplicates_match_name_and_content() {
    let drive = DummyDrive::with_shape(Shape::new()).await;
    let client = drive.client().await;
    let library = client.photo_library().await.unwrap();

    let found = client
        .find_photo_duplicates(&library, "beach.jpg", &sha1_hex(CONTENT).to_uppercase())
        .await
        .unwrap();

    assert_eq!(found, [LinkId::from(DUPLICATE)]);
    assert_eq!(
        drive.last_body("POST /drive/volumes/volume/photos/duplicates")["NameHashes"][0].as_str(),
        Some(lookup_hash(drive.root_hash(), "beach.jpg").as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cross_volume_copy_retries_with_related() {
    let drive = DummyDrive::with_shape(Shape::new()).await;
    let client = drive.client().await;
    let library = client.photo_library().await.unwrap();
    let album = client.create_album(&library, "Summer").await.unwrap();
    let shot = client
        .file(
            &VolumeId::from(ELSEWHERE),
            &LinkId::from(SHOT),
            library.root(),
        )
        .await
        .unwrap();
    assert_eq!(
        shot.link().volume_id().map(|id| id.as_str()),
        Some(ELSEWHERE)
    );

    let added = client
        .add_to_album(
            &library,
            &album,
            library.root(),
            std::slice::from_ref(&shot),
        )
        .await
        .unwrap();
    assert_eq!(added.len(), 1);
    assert!(added[0].is_ok(), "{:?}", added[0].error());

    let copies = drive.bodies(COPY);
    let first = &copies[0];
    let related: Vec<&str> = first["Photos"]["RelatedPhotos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|related| related["LinkID"].as_str())
        .collect();
    assert_eq!(related, [SHOT_MOTION]);
    let retried = &copies[1];
    let related: Vec<&str> = retried["Photos"]["RelatedPhotos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|related| related["LinkID"].as_str())
        .collect();
    assert_eq!(related, [SHOT_BURST, SHOT_MOTION]);
    assert_eq!(retried["TargetVolumeID"].as_str(), Some("volume"));
    assert_eq!(retried["TargetParentLinkID"].as_str(), Some(ALBUM));
    assert_eq!(
        retried["Photos"]["ContentHash"].as_str().map(str::to_owned),
        album.hash(&sha1_hex(CONTENT)).ok()
    );
    assert!(retried["NodePassphraseSignature"].is_null());
    let name = drive
        .pgp()
        .decrypt()
        .with_key(album.keys().key().clone())
        .message(retried["Name"].as_str().unwrap())
        .unwrap();
    assert_eq!(name.data(), b"shot.jpg");

    let copied = client
        .copy_photo(&library, library.root(), library.root(), &shot)
        .await
        .unwrap();
    assert_eq!(copied.as_str(), COPIED);
}
