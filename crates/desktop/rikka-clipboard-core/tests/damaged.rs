use rikka_clipboard_core::dib::{self, Rgba};
use rikka_clipboard_core::hdrop;
use rikka_test_property::Property;

#[test]
fn damaged_pictures_never_panic() {
    let original = dib::encode_v5(&Rgba {
        width: 5,
        height: 3,
        pixels: (0..60).collect(),
    })
    .unwrap();
    Property::new().cases(2048).check(
        |source| source.mutate(&original),
        |bytes| {
            if let Some(picture) = dib::decode(&bytes) {
                let expected = picture.width as usize * picture.height as usize * 4;
                assert_eq!(picture.pixels.len(), expected);
            }
        },
    );
}

#[test]
fn damaged_file_lists_never_panic() {
    let uris = [
        "file:///C:/one.txt".to_owned(),
        "file:///D:/二.txt".to_owned(),
    ];
    let original = hdrop::encode(&uris).unwrap();
    Property::new().cases(2048).check(
        |source| source.mutate(&original),
        |bytes| {
            let _ = hdrop::decode(&bytes);
        },
    );
}
