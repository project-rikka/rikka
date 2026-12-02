use rikka_proton_drive::{Error, LinkId, ShareId, VolumeId};
use rikka_test_proton_drive::{DummyDrive, Shape};

#[tokio::test(flavor = "multi_thread")]
async fn rejects_root_missing_from_share() {
    let drive = DummyDrive::with_shape(Shape::new()).await;
    let client = drive.client().await;

    let refused = client
        .open_root(
            &VolumeId::from("volume"),
            &ShareId::from("share"),
            &LinkId::from("folder"),
        )
        .await
        .unwrap_err();

    assert!(matches!(refused, Error::MovedRoot(_)), "{refused}");
}
