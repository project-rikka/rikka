use rikka_clipboard_core::dib::{self, Rgba};

#[test]
fn dib_v5_round_trips_straight_alpha() {
    let picture = Rgba {
        width: 2,
        height: 2,
        pixels: vec![
            255, 0, 0, 255, 0, 255, 0, 128, //
            0, 0, 255, 0, 10, 20, 30, 40,
        ],
    };
    let encoded = dib::encode_v5(&picture).unwrap();
    assert_eq!(encoded.len(), 124 + 16);
    assert_eq!(dib::decode(&encoded), Some(picture));
}
