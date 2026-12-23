use std::fs::File;
use std::io::Write;

use rikka_file_kind::{Extent, Kind, probe};

fn written(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("rikka-file-kind-{name}"));
    let mut file = File::create(&path).expect("a file to probe");
    file.write_all(bytes).expect("writing the file");
    path
}

#[test]
fn probes_picture_without_decoding() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&7_u32.to_be_bytes());
    png.extend_from_slice(&5_u32.to_be_bytes());
    let path = written("picture.png", &png);

    let Ok(Some(media)) = probe(&path) else {
        panic!("a PNG is media");
    };
    assert_eq!(media.kind(), Kind::Picture);
    assert_eq!(media.format.name(), "PNG");
    assert_eq!(media.extent, Extent::new(7, 5));
    assert_eq!(media.bytes, png.len() as u64);
}

#[test]
fn text_that_draws_is_told_from_binary_pictures() {
    let drawing = probe(&written(
        "mark.svg",
        b"<svg xmlns='http://www.w3.org/2000/svg'/>",
    ));
    let Ok(Some(drawing)) = drawing else {
        panic!("an SVG is media");
    };
    assert_eq!(drawing.kind(), Kind::Text);
    assert!(drawing.textual && drawing.format.is_drawing());

    let scene = probe(&written("scene.gltf", b"{\"asset\":{\"version\":\"2.0\"}}"));
    assert!(matches!(scene, Ok(Some(media)) if media.kind() == Kind::Model && media.textual));

    let picture = probe(&written("dot.png", b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"));
    assert!(matches!(picture, Ok(Some(media)) if !media.textual));
}

#[test]
fn stamp_follows_content() {
    let stamp = |bytes: &[u8]| {
        probe(&written("rewritten.txt", bytes))
            .expect("a readable file")
            .expect("a text file")
            .stamp
    };
    let first = stamp(b"one");
    assert_ne!(first, stamp(b"three"));

    let path = written("resting.txt", b"one");
    let read = || {
        probe(&path)
            .expect("a readable file")
            .map(|media| media.stamp)
    };
    assert_eq!(read(), read());
}

#[test]
fn missing_file_is_reported() {
    let missing = std::env::temp_dir().join("rikka-file-kind-no-such-file");
    std::fs::remove_file(&missing).ok();
    assert!(probe(&missing).is_err());

    assert!(probe(&std::env::temp_dir()).is_err(), "nor is a directory");
}
