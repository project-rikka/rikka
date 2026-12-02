use ade_thread::Attachment;
use rikka_llm::{Content, Media};

use crate::support::PNG;

#[test]
fn attachment_type_is_sniffed_from_content() {
    let at = tempfile::tempdir().expect("temp dir should be created");
    for (name, bytes) in [
        ("shot.PNG", PNG.as_slice()),
        ("notes.pdf", PNG.as_slice()),
        ("main.rs", b"fn main() {}".as_slice()),
        ("Makefile", b"all:\n\tcargo build\n".as_slice()),
        ("scan.txt", b"%PDF-1.7\n%\xc7\xec\x8f\xa2\n".as_slice()),
    ] {
        std::fs::write(at.path().join(name), bytes).expect("file should be written");
    }
    let read =
        |name: &str| Attachment::read(&at.path().join(name)).expect("attachment should read");

    let shot = read("shot.PNG");
    assert_eq!(shot.media(), Media::Png);
    assert_eq!(shot.name(), "shot.PNG");
    assert_eq!(shot.extent(), Some((2, 1)));
    assert!(matches!(shot.content(), Content::Image(_)));
    assert_eq!(read("notes.pdf").media(), Media::Png);
    let source = read("main.rs");
    assert_eq!(source.media(), Media::PlainText);
    assert!(matches!(source.content(), Content::Document(_)));
    assert_eq!(read("Makefile").media(), Media::PlainText);
    assert_eq!(read("scan.txt").media(), Media::Pdf);
}

#[test]
fn rejects_mismatched_attachment() {
    let at = tempfile::tempdir().expect("temp dir should be created");
    let huge = at.path().join("huge.png");
    std::fs::write(&huge, vec![0u8; 3 * 1024 * 1024 + 1]).expect("file should be written");
    std::fs::write(at.path().join("a.bin"), [0xff, 0xfe, 0x00]).expect("file should be written");
    std::fs::create_dir(at.path().join("shots")).expect("directory should be created");

    for (name, content) in [
        ("huge.png", "more than"),
        ("a.bin", "not a picture"),
        ("shots", "folder"),
    ] {
        let refused = Attachment::read(&at.path().join(name)).expect_err("it is refused");
        assert!(refused.to_string().contains(content), "{name}: {refused}");
    }
    assert!(Attachment::read(&at.path().join("nowhere.png")).is_err());
    assert!(Attachment::new("pasted.png", Media::Png, vec![0u8; 3 * 1024 * 1024 + 1]).is_err());

    let refused = Attachment::new("shot.png", Media::Png, *b"not a picture at all")
        .expect_err("no header can be read off it");
    assert!(refused.to_string().contains("not a picture"), "{refused}");
    let lied =
        Attachment::new("shot.jpg", Media::Jpeg, PNG).expect_err("the header says something else");
    assert!(lied.to_string().contains("image/png"), "{lied}");
}
