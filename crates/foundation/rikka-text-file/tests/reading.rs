use std::fs;

use rikka_encoding::{EUC_JP, SHIFT_JIS, UTF_8};
use rikka_text_file::{Format, Stamp, TextFile};

use crate::scratch;

#[test]
fn reopening_with_encoding_reinterprets_bytes() {
    let path = scratch("reopen");
    let prose = "吾輩は猫である。名前はまだ無い。\n";
    fs::write(&path, Format::new(EUC_JP, false).encode(prose).unwrap()).unwrap();

    let reopened = TextFile::read_as(&path, EUC_JP).expect("a readable file");
    assert_eq!(reopened.text, prose);
    assert_eq!(reopened.format, Format::new(EUC_JP, false));

    let misread = TextFile::read_as(&path, SHIFT_JIS).expect("a readable file");
    assert_ne!(misread.text, prose);
    assert_eq!(misread.format.encoding, SHIFT_JIS);
}

#[test]
fn unreadable_bytes_are_told() {
    let path = scratch("damaged");
    fs::write(&path, SHIFT_JIS.encode("吾輩は猫である。").0).unwrap();

    let guessed = TextFile::read(&path).expect("a readable file");
    assert!(!guessed.damaged, "{:?}", guessed.text);
    let misread = TextFile::read_as(&path, UTF_8).expect("a readable file");
    assert!(misread.damaged, "{:?}", misread.text);
}

#[test]
fn oversized_file_reads_truncated() {
    let path = scratch("oversized");
    let limit = usize::try_from(TextFile::LIMIT).unwrap();
    let mut bytes = vec![b'a'; limit + 16];
    bytes[limit - 1] = b'\n';
    fs::write(&path, &bytes).unwrap();

    let read = TextFile::read(&path).expect("a readable file");
    assert!(read.truncated);
    assert_eq!(read.text.len(), limit);
    assert_eq!(read.format, Format::new(UTF_8, false));
}

#[test]
fn stamp_follows_writes_and_removal() {
    let path = scratch("stamp");
    assert_eq!(Stamp::read(&path).unwrap(), None);

    let written = TextFile::write(&path, "first\n", Format::default()).expect("a write");
    assert_eq!(Stamp::read(&path).unwrap(), Some(written));
    assert_eq!(TextFile::read(&path).unwrap().stamp, written);

    let rewritten = TextFile::write(&path, "second, longer\n", Format::default()).unwrap();
    assert_ne!(rewritten, written);

    fs::remove_file(&path).unwrap();
    assert_eq!(Stamp::read(&path).unwrap(), None);
}
