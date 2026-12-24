use std::io::{Cursor, Read, Write};

use rikka_strict_zip::{Archive, Error, Limits, Packed, Writer};
use zip::write::SimpleFileOptions;

use crate::support::{ENTRIES, MEDIA_TYPE, contents, sample};

#[test]
fn other_readers_see_same_contents() {
    let file = sample();
    let mut archive = zip::ZipArchive::new(Cursor::new(&file)).unwrap();
    assert_eq!(archive.len(), ENTRIES.len() + 1);
    for (name, bytes) in ENTRIES {
        let mut read = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut read)
            .unwrap();
        assert_eq!(read, bytes, "{name}");
    }
}

#[test]
fn equal_entries_give_equal_files() {
    assert_eq!(sample(), sample());
}

#[test]
fn every_changed_byte_is_refused_or_harmless() {
    let file = sample();
    let expected = contents(&file).unwrap();
    for at in 0..file.len() {
        for flip in [0x01, 0x80, 0xff] {
            let mut damaged = file.clone();
            damaged[at] ^= flip;
            if let Ok(read) = contents(&damaged) {
                assert_eq!(read, expected, "byte {at} changed by {flip:#x}");
            }
        }
    }
}

#[test]
fn every_cut_and_every_addition_is_refused() {
    let file = sample();
    for length in 0..file.len() {
        assert!(contents(&file[..length]).is_err(), "cut at {length}");
    }
    for (what, longer) in [
        ("prefix", [b"x", &file[..]].concat()),
        ("suffix", [&file[..], b"x"].concat()),
    ] {
        assert!(contents(&longer).is_err(), "{what}");
    }
}

#[test]
fn ordinary_archives_are_refused() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("mimetype", options).unwrap();
    writer.write_all(MEDIA_TYPE.as_bytes()).unwrap();
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o755);
    writer.start_file("model.json", options).unwrap();
    let file = writer.finish().unwrap().into_inner();
    assert!(contents(&file).is_err());
}

#[test]
fn declared_sizes_are_checked_before_unpacking() {
    let limits = Limits {
        max_total_bytes: 200,
        ..Limits::FORMAT
    };
    let file = sample();
    let refused = Archive::open(&file[..], MEDIA_TYPE, &limits);
    assert!(matches!(refused, Err(Error::TooLarge { .. })));
}

#[test]
fn unsafe_and_repeated_names_are_refused() {
    let mut writer = Writer::new(Vec::new(), MEDIA_TYPE).unwrap();
    for name in [
        "", "/a", "a/", "a//b", "../a", "a/./b", "a\\b", "c:a", "名", "a b", "mimetype",
    ] {
        assert!(writer.add(name, &Packed::stored(b"")).is_err(), "{name}");
    }
    writer.add("a", &Packed::stored(b"")).unwrap();
    assert!(writer.add("A", &Packed::stored(b"")).is_err());
}

#[test]
fn foreign_media_type_is_refused() {
    let file = sample();
    let refused = Archive::open(&file[..], "application/x-other", &Limits::FORMAT);
    assert!(matches!(refused, Err(Error::MediaType { .. })));
}
