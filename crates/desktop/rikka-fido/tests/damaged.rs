use rikka_fido::cbor::Value;
use rikka_test_property::Property;

#[test]
fn any_bytes_that_decode_encode_to_the_same_value() {
    let whole = Value::map([
        (Value::from(1), Value::bytes([7; 40])),
        (Value::from("rk"), Value::from(true)),
        (
            Value::from(-2),
            Value::array([Value::from("usb"), Value::array([1, 300, 70_000])]),
        ),
    ])
    .encode();
    Property::new().cases(4096).check(
        |source| match source.bool() {
            true => source.damage(&whole).0,
            false => source.bytes(0..=64),
        },
        |bytes| {
            if let Ok((value, used)) = Value::decode_prefix(&bytes) {
                assert!(used <= bytes.len());
                let encoded = value.encode();
                let again = Value::decode(&encoded).expect("an encoded value decodes");
                assert_eq!(again.encode(), encoded);
            }
        },
    );
}
