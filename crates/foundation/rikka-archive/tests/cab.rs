use std::fs;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use rikka_archive::{Archive, ArchiveWriter, Compression, Error, Format};

const FIXTURES: &str = "crates/foundation/rikka-archive/tests/data/cab";
const MAY_6_2024_07_08_10: u64 = 1_714_979_290;
const DOS_DATE: u16 = (2024 - 1980) << 9 | 5 << 5 | 6;
const DOS_TIME: u16 = 7 << 11 | 8 << 5 | 5;
const READ_ONLY: u16 = 0x01;
const EXECUTE: u16 = 0x40;
const NAME_IS_UTF: u16 = 0x80;
const NESTED_LEN: usize = 14_689_228;
const NESTED_ENTRY_LEN: u64 = 65_535 * 32_768;
const NESTED_LINE: &str = "Fabulous secret powers were revealed to me the day I held aloft\n";
const NESTED_PREFIX: usize = 3 << 20;

pub(crate) fn fixture(name: &str) -> PathBuf {
    PathBuf::from(FIXTURES).join(name)
}

fn lines(count: usize) -> Vec<u8> {
    (0..count)
        .flat_map(|line| format!("line {line:04} of the cabinet test\n").into_bytes())
        .collect()
}

pub(crate) fn stored_cabinet(files: &[(&[u8], u16, &[u8])]) -> Vec<u8> {
    let data: Vec<u8> = files
        .iter()
        .flat_map(|file| file.2.iter().copied())
        .collect();
    let table_len: usize = files.iter().map(|file| 16 + file.0.len() + 1).sum();
    let files_offset = 36 + 8;
    let data_offset = files_offset + table_len;
    let total = data_offset + 8 + data.len();

    let mut cabinet = Vec::with_capacity(total);
    cabinet.extend_from_slice(b"MSCF\0\0\0\0");
    cabinet.extend_from_slice(&(total as u32).to_le_bytes());
    cabinet.extend_from_slice(&0u32.to_le_bytes());
    cabinet.extend_from_slice(&(files_offset as u32).to_le_bytes());
    cabinet.extend_from_slice(&0u32.to_le_bytes());
    cabinet.extend_from_slice(&[3, 1]);
    for field in [1, files.len() as u16, 0, 0, 0] {
        cabinet.extend_from_slice(&field.to_le_bytes());
    }
    cabinet.extend_from_slice(&(data_offset as u32).to_le_bytes());
    cabinet.extend_from_slice(&1u16.to_le_bytes());
    cabinet.extend_from_slice(&0u16.to_le_bytes());

    let mut offset = 0u32;
    for (name, attributes, contents) in files {
        cabinet.extend_from_slice(&(contents.len() as u32).to_le_bytes());
        cabinet.extend_from_slice(&offset.to_le_bytes());
        for field in [0, DOS_DATE, DOS_TIME, *attributes] {
            cabinet.extend_from_slice(&field.to_le_bytes());
        }
        cabinet.extend_from_slice(name);
        cabinet.push(0);
        offset += contents.len() as u32;
    }

    cabinet.extend_from_slice(&0u32.to_le_bytes());
    cabinet.extend_from_slice(&(data.len() as u16).to_le_bytes());
    cabinet.extend_from_slice(&(data.len() as u16).to_le_bytes());
    cabinet.extend_from_slice(&data);
    cabinet
}

fn names(archive: &Archive) -> Vec<&str> {
    archive.entries().iter().map(|entry| entry.name()).collect()
}

#[test]
fn every_compression_method_decodes() {
    let path = fixture("mszip_lzx_qtm.cab");
    assert_eq!(rikka_archive::detect(&path).unwrap(), Format::Cab);

    let mut archive = Archive::open(&path).unwrap();
    assert_eq!(archive.format(), Format::Cab);
    assert_eq!(names(&archive), ["mszip.txt", "lzx.txt", "qtm.txt"]);

    let rule = "-".repeat(65);
    let expected = [
        (
            Compression::MsZip,
            "If you can read this, the MSZIP decompressor is working!\n".to_owned(),
        ),
        (
            Compression::Lzx,
            format!("{rule}\nIf you can read this, the LZX decompressor is working!\n{rule}\n"),
        ),
        (
            Compression::Quantum,
            "If you can read this, the Quantum decompressor is working!\n".to_owned(),
        ),
    ];
    for (index, (compression, text)) in expected.iter().enumerate() {
        assert_eq!(archive.entries()[index].compression(), Some(*compression));
        assert_eq!(
            archive.read_entry(index).unwrap(),
            text.as_bytes(),
            "{compression}"
        );
    }
}

#[test]
fn makecab_lzx_cabinet_holds_cabinet_of_every_method() {
    let mut outer = Archive::open(fixture("large-files-cab.cab")).unwrap();
    assert_eq!(outer.entries()[0].name(), "large-files.cab");
    assert_eq!(outer.entries()[0].compression(), Some(Compression::Lzx));
    let nested = outer.read_entry(0).unwrap();
    assert_eq!(nested.len(), NESTED_LEN);

    let mut nested = Archive::from_reader(Cursor::new(nested)).unwrap();
    let listed: Vec<(&str, u64, Option<Compression>)> = nested
        .entries()
        .iter()
        .map(|entry| (entry.name(), entry.size(), entry.compression()))
        .collect();
    assert_eq!(
        listed,
        [
            ("mszip-2gb.txt", NESTED_ENTRY_LEN, Some(Compression::MsZip)),
            ("lzx15-2gb.txt", NESTED_ENTRY_LEN, Some(Compression::Lzx)),
            ("lzx21-2gb.txt", NESTED_ENTRY_LEN, Some(Compression::Lzx)),
        ]
    );

    let expected = NESTED_LINE.repeat(NESTED_PREFIX / NESTED_LINE.len() + 1);
    for index in 0..nested.len() {
        let mut prefix = Vec::new();
        nested
            .read_each(&[index], &mut |_, reader| {
                reader.take(NESTED_PREFIX as u64).read_to_end(&mut prefix)?;
                Ok(())
            })
            .unwrap();
        assert!(
            prefix == expected.as_bytes()[..NESTED_PREFIX],
            "{} differs from the repeated line",
            nested.entries()[index].name()
        );
    }
}

#[test]
fn tool_written_cabinets_keep_contents_and_metadata() {
    for (name, count, compression) in [
        ("mszip.cab", 4000, Compression::MsZip),
        ("stored.cab", 1100, Compression::Stored),
    ] {
        let mut archive = Archive::open(fixture(name)).unwrap();
        assert_eq!(names(&archive), ["text/lines.txt", "日本語.txt"], "{name}");

        let entry = archive.entry(0).unwrap();
        assert_eq!(entry.compression(), Some(compression));
        assert_eq!(
            entry.modified(),
            Some(UNIX_EPOCH + Duration::from_secs(MAY_6_2024_07_08_10))
        );
        assert_eq!(entry.mode(), Some(0o100_644));

        assert!(archive.read_entry(0).unwrap() == lines(count), "{name}");
        assert_eq!(
            archive.read_entry_by_name("日本語.txt").unwrap(),
            "こんにちは\n".as_bytes()
        );
    }
}

#[test]
fn extraction_writes_files_with_their_dates() {
    let directory = tempfile::tempdir().unwrap();
    let out = directory.path().join("out");

    let summary = rikka_archive::extract(fixture("mszip.cab"), &out).unwrap();
    assert_eq!(summary.files, 2);
    let path = out.join("text").join("lines.txt");
    assert_eq!(fs::read(&path).unwrap(), lines(4000));
    assert_eq!(
        fs::metadata(&path).unwrap().modified().unwrap(),
        UNIX_EPOCH + Duration::from_secs(MAY_6_2024_07_08_10)
    );
    assert_eq!(
        fs::read(out.join("日本語.txt")).unwrap(),
        "こんにちは\n".as_bytes()
    );
}

#[test]
fn entries_read_in_any_order_across_folders() {
    let expected: [&[u8]; 4] = [
        b"This is compressed with MS-ZIP\n",
        b"This also is compressed with MS-ZIP\n",
        b"This is LZX compressed\n",
        b"This is also LZX compressed\n",
    ];
    let mut archive = Archive::open(fixture("normal_2files_2folders.cab")).unwrap();

    let mut seen = Vec::new();
    archive
        .read_each(&[3, 0, 2, 1], &mut |index, reader| {
            let mut data = Vec::new();
            reader.read_to_end(&mut data)?;
            seen.push((index, data));
            Ok(())
        })
        .unwrap();
    let order: Vec<usize> = seen.iter().map(|(index, _)| *index).collect();
    assert_eq!(order, [0, 1, 2, 3]);
    for (index, data) in seen {
        assert_eq!(data, expected[index]);
    }

    for index in [3, 2, 1, 0, 3] {
        assert_eq!(archive.read_entry(index).unwrap(), expected[index]);
    }
}

#[test]
fn reserved_areas_are_skipped() {
    let mut archive = Archive::open(fixture("reserve_HFD.cab")).unwrap();
    assert_eq!(names(&archive), ["test1.txt", "test2.txt"]);
    assert_eq!(archive.read_entry(0).unwrap(), b"TEST\n");
    assert_eq!(archive.read_entry(1).unwrap(), b"test\n");
}

#[test]
fn damaged_data_block_fails_its_checksum() {
    let mut bytes = fs::read(fixture("mszip.cab")).unwrap();
    let last = bytes.len() - 100;
    bytes[last] ^= 0x10;

    let mut archive = Archive::from_reader(Cursor::new(bytes)).unwrap();
    let result = archive.read_entry(0);
    assert!(
        matches!(&result, Err(Error::Damaged(reason)) if reason.contains("checksum")),
        "{result:?}"
    );
}

#[test]
fn cabinet_sets_are_listed_but_not_read() {
    let mut archive = Archive::open(fixture("multi_basic_pt1.cab")).unwrap();
    assert_eq!(names(&archive), ["test1.txt", "test2.txt", "test3.txt"]);
    let result = archive.read_entry(2);
    assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
}

#[test]
fn attributes_and_name_encodings_are_honoured() {
    let cabinet = stored_cabinet(&[
        (b"bin\\run.exe", EXECUTE, b"MZ"),
        (b"locked.txt", READ_ONLY, b"locked"),
        ("été.txt".as_bytes(), NAME_IS_UTF, b"summer"),
    ]);
    let mut archive = Archive::from_reader(Cursor::new(cabinet)).unwrap();
    assert_eq!(names(&archive), ["bin/run.exe", "locked.txt", "été.txt"]);

    let modes: Vec<Option<u32>> = archive.entries().iter().map(|entry| entry.mode()).collect();
    assert_eq!(modes, [Some(0o100_755), Some(0o100_444), Some(0o100_644)]);
    assert_eq!(archive.read_entry(2).unwrap(), b"summer");

    let directory = tempfile::tempdir().unwrap();
    archive.extract(directory.path()).unwrap();
    assert_eq!(
        fs::read(directory.path().join("bin").join("run.exe")).unwrap(),
        b"MZ"
    );
}

#[test]
fn undeclared_name_encodings_are_recovered() {
    let archive = Archive::open(fixture("encoding-sjis.cab")).unwrap();
    assert_eq!(archive.entries()[0].name(), "猿も木から落ちる");
}

#[test]
fn cabinets_embedded_in_an_executable_are_found() {
    let cabinet = fs::read(fixture("mszip.cab")).unwrap();
    let mut executable = b"MZ\x90\0".to_vec();
    executable.resize(4096, 0xCC);
    executable.extend_from_slice(b"MSCF\0\0\0\0\xff\xff\xff\xffjunk");
    executable.extend_from_slice(&cabinet);
    executable.extend_from_slice(b"MSCF trailing overlay");

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("setup.exe");
    fs::write(&path, &executable).unwrap();

    assert!(matches!(Archive::open(&path), Err(Error::UnknownFormat)));
    let mut cabinets = Archive::open_cabinets(&path).unwrap();
    assert_eq!(cabinets.len(), 1);
    assert_eq!(names(&cabinets[0]), ["text/lines.txt", "日本語.txt"]);
    assert!(cabinets[0].read_entry(0).unwrap() == lines(4000));

    let out = directory.path().join("out");
    cabinets[0].extract(&out).unwrap();
    assert_eq!(
        fs::read(out.join("text").join("lines.txt")).unwrap(),
        lines(4000)
    );
}

#[test]
fn every_cabinet_in_a_file_is_found() {
    let mut cabinets = Archive::open_cabinets(fixture("search.cab")).unwrap();
    let listed: Vec<&str> = cabinets.iter().flat_map(|cabinet| names(cabinet)).collect();
    let words = ["hello", "there", "general", "kenobi"];
    let pairs = words.iter().flat_map(|word| {
        let pair = [format!("{word}.cab"), format!("{word}.txt")];
        [pair.clone(), pair].into_iter().flatten()
    });
    let expected: Vec<String> = words
        .iter()
        .map(|word| format!("{word}.cab"))
        .chain(words.iter().map(|word| format!("{word}.txt")))
        .chain(pairs)
        .collect();
    assert_eq!(listed, expected);

    for cabinet in &mut cabinets {
        for index in 0..cabinet.len() {
            let name = cabinet.entries()[index].name().to_owned();
            let data = cabinet.read_entry(index).unwrap();
            let (word, extension) = name.split_once('.').unwrap();
            match extension {
                "txt" => assert_eq!(data, format!("{word}\n").as_bytes()),
                _ => {
                    let mut inner = Archive::from_reader(Cursor::new(data)).unwrap();
                    assert_eq!(names(&inner), [format!("{word}.txt")]);
                    assert_eq!(inner.read_entry(0).unwrap(), format!("{word}\n").as_bytes());
                }
            }
        }
    }
}

#[test]
fn files_without_cabinets_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("notes.txt");
    fs::write(
        &path,
        b"MSCF is the cabinet signature, but this is plain text",
    )
    .unwrap();
    assert!(matches!(
        Archive::open_cabinets(&path),
        Err(Error::UnknownFormat)
    ));
}

#[test]
fn cabinets_are_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("out.cab");
    assert!(!Format::Cab.is_writable());
    assert!(matches!(
        ArchiveWriter::create(&path),
        Err(Error::Unsupported(_))
    ));
    assert!(!path.exists());
}
