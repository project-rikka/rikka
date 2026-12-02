use rikka_proton_drive::DeviceType;
use rikka_proton_pgp::LockedKey;
use rikka_test_proton_drive::{DummyDrive, Shape};

#[tokio::test(flavor = "multi_thread")]
async fn new_device_gets_share_and_root() {
    let drive = DummyDrive::with_shape(Shape::new()).await;
    let client = drive.client().await;

    let device = client
        .create_device("Laptop", DeviceType::Linux)
        .await
        .unwrap();
    assert_eq!(device.device().kind(), DeviceType::Linux);
    assert_eq!(device.name(), "Laptop");
    let listed = client.devices().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id(), device.device().id());
    assert_eq!(listed[0].share_id(), device.share().id());

    let body = drive.last_body("POST /drive/devices");
    assert_eq!(body["Device"]["Type"].as_i64(), Some(3));
    assert_eq!(body["Device"]["SyncState"].as_i64(), Some(0));
    assert_eq!(body["Share"]["AddressKeyID"].as_str(), Some("address-key"));
    let share_passphrase = drive.decrypt_text(
        &drive.owner().address,
        body["Share"]["Passphrase"].as_str().unwrap(),
    );
    let share_key = LockedKey::import(body["Share"]["Key"].as_str().unwrap())
        .unwrap()
        .unlock(share_passphrase)
        .unwrap();
    assert_eq!(
        drive.decrypt_text(&share_key, body["Link"]["Name"].as_str().unwrap()),
        "Laptop"
    );
}
