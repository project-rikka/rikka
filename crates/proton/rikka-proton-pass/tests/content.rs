use rikka_proton_pass::{Error, Item};

#[test]
fn rejects_corrupt_bytes() {
    assert!(matches!(
        Item::decode(&[0x0a, 0x05, 0x00]).unwrap_err(),
        Error::Malformed { .. }
    ));
}
