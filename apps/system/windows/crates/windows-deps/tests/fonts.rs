use std::fs;

use rikka_archive::ArchiveWriter;
use rikka_net::CancelToken;
use windows_deps::{
    Category, Dependency, Error, Extract, Folder, FontReplacement, Member, Source, Step,
};
use windows_registry::{KeyPath, RootKey, Value};

use crate::support::{FakeExecutor, Scratch, Server, plan_of, served};

const WINDOWS: (u16, u16, u16) = (3, 1, 0x0409);

const MACINTOSH: (u16, u16, u16) = (1, 0, 0);

const FULL_NAME: u16 = 4;

struct Face {
    tables: Vec<([u8; 4], Vec<u8>)>,
}

fn name_table(names: &[((u16, u16, u16), u16, &str)]) -> Vec<u8> {
    let mut storage = Vec::new();
    let mut records = Vec::new();
    for &((platform, encoding, language), id, text) in names {
        let bytes: Vec<u8> = if platform == 3 {
            text.encode_utf16().flat_map(u16::to_be_bytes).collect()
        } else {
            text.as_bytes().to_vec()
        };
        for field in [
            platform,
            encoding,
            language,
            id,
            bytes.len() as u16,
            storage.len() as u16,
        ] {
            records.extend(field.to_be_bytes());
        }
        storage.extend(bytes);
    }
    let mut table = Vec::new();
    for field in [0, names.len() as u16, (6 + records.len()) as u16] {
        table.extend(field.to_be_bytes());
    }
    table.extend(records);
    table.extend(storage);
    table
}

fn face(outlines: &[u8; 4], names: &[((u16, u16, u16), u16, &str)]) -> Face {
    Face {
        tables: vec![(*outlines, vec![0; 4]), (*b"name", name_table(names))],
    }
}

fn assemble(faces: &[Face], collection: bool) -> Vec<u8> {
    let header = if collection { 12 + 4 * faces.len() } else { 0 };
    let directories: Vec<usize> = faces
        .iter()
        .map(|face| 12 + 16 * face.tables.len())
        .collect();
    let mut data_offset = header + directories.iter().sum::<usize>();
    let mut font = Vec::new();
    if collection {
        font.extend(b"ttcf");
        font.extend(0x0001_0000_u32.to_be_bytes());
        font.extend((faces.len() as u32).to_be_bytes());
        let mut offset = header;
        for size in &directories {
            font.extend((offset as u32).to_be_bytes());
            offset += size;
        }
    }
    let mut data = Vec::new();
    for face in faces {
        font.extend(0x0001_0000_u32.to_be_bytes());
        font.extend((face.tables.len() as u16).to_be_bytes());
        font.extend([0; 6]);
        for (tag, table) in &face.tables {
            font.extend(tag);
            font.extend([0; 4]);
            font.extend((data_offset as u32).to_be_bytes());
            font.extend((table.len() as u32).to_be_bytes());
            data.extend(table);
            while data.len() % 4 != 0 {
                data.push(0);
            }
            data_offset = header + directories.iter().sum::<usize>() + data.len();
        }
    }
    font.extend(data);
    font
}

fn font_archive(scratch: &Scratch, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let path = scratch.folder.path().join("fonts.zip");
    let mut writer = ArchiveWriter::create(&path).expect("archive is created");
    for (name, bytes) in files {
        writer.add_bytes(name, bytes).expect("font is added");
    }
    writer.finish().expect("archive is written");
    fs::read(&path).expect("archive is readable")
}

fn fonts_dependency(server: &Server, archive: Vec<u8>) -> Dependency {
    Dependency {
        id: "fonts",
        name: "fonts",
        category: Category::Fonts,
        version: "1",
        requires: &[],
        conflicts: &[],
        steps: Box::leak(Box::new([
            Step::Download(served(server, "fonts.zip", archive)),
            Step::Extract(Extract {
                from: Source::File("fonts.zip"),
                members: &[Member {
                    pattern: "*.tt?",
                    rename: None,
                }],
                into: Folder::Fonts,
            }),
            Step::RegisterFonts,
            Step::FontReplacements(&[FontReplacement {
                alias: "ＭＳ ゴシック",
                font: "Rikka Sample",
            }]),
        ])),
    }
}

#[test]
fn fonts_are_registered_by_their_names() {
    let scratch = Scratch::new();
    let server = Server::start();
    let sample = assemble(
        &[face(
            b"glyf",
            &[
                (MACINTOSH, FULL_NAME, "Mac Sample"),
                (WINDOWS, FULL_NAME, "Rikka Sample"),
            ],
        )],
        false,
    );
    let pair = assemble(
        &[
            face(b"CFF ", &[(WINDOWS, FULL_NAME, "Rikka Pair")]),
            face(b"CFF ", &[(MACINTOSH, FULL_NAME, "Rikka Pair Bold")]),
        ],
        true,
    );
    let archive = font_archive(
        &scratch,
        &[("Fonts/Sample.TTF", sample), ("Pair.ttc", pair)],
    );
    let (result, _) = scratch.install(
        &plan_of(vec![fonts_dependency(&server, archive)], &["fonts"]),
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    result.expect("install succeeds");
    assert!(
        scratch
            .prefix
            .drive_c()
            .join("windows/Fonts/sample.ttf")
            .is_file()
    );
    let registry = scratch
        .prefix
        .lock_exclusive()
        .expect("locked")
        .registry()
        .expect("registry");
    let text = |value: &str| Some(Value::String(value.to_owned()));
    for key in [
        "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Fonts",
    ] {
        let key = KeyPath::new(RootKey::LocalMachine, key);
        assert_eq!(
            registry.value(&key, "Rikka Sample (TrueType)"),
            text("sample.ttf")
        );
        assert_eq!(
            registry.value(&key, "Rikka Pair (OpenType)"),
            text("pair.ttc")
        );
        assert_eq!(
            registry.value(&key, "Rikka Pair Bold (OpenType)"),
            text("pair.ttc")
        );
    }
    assert_eq!(
        registry.value(
            &KeyPath::new(RootKey::CurrentUser, "Software\\Wine\\Fonts\\Replacements"),
            "ＭＳ ゴシック"
        ),
        text("Rikka Sample")
    );
}

#[test]
fn unreadable_fonts_fail() {
    let scratch = Scratch::new();
    let server = Server::start();
    let archive = font_archive(&scratch, &[("broken.ttf", b"not a font".to_vec())]);
    let (result, _) = scratch.install(
        &plan_of(vec![fonts_dependency(&server, archive)], &["fonts"]),
        &mut FakeExecutor::new(&scratch.prefix),
        CancelToken::new(),
    );
    assert!(matches!(result, Err(Error::UnreadableFont { .. })));
}
