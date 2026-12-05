use std::fs::File;
use std::io::Cursor;
use std::path::Path;

use rikka_archive::{Archive, ArchiveWriter, CreateOptions, Error, Format};
use rikka_test_property::{Property, Source};

use crate::cab::{fixture, stored_cabinet};
use crate::sweep::{entry_names_stay_inside, link_targets_stay_inside};

const SHORT: u32 = 5;
const HOSTILE_CABINETS: [&str; 10] = [
    "bad_folderindex.cab",
    "cve-2010-2800-mszip-infinite-loop.cab",
    "cve-2014-9556-qtm-infinite-loop.cab",
    "cve-2014-9732-folders-segfault.cab",
    "cve-2015-4470-mszip-over-read.cab",
    "cve-2015-4471-lzx-under-read.cab",
    "cve-2018-18584-qtm-max-size-block.cab",
    "lzx-main-tree-no-lengths.cab",
    "lzx-premature-matches.cab",
    "partial_shortfile2.cab",
];
const MUTATED_CABINETS: [&str; 4] = [
    "mszip_lzx_qtm.cab",
    "normal_2files_2folders.cab",
    "reserve_HFD.cab",
    "mszip.cab",
];

fn read_everything(archive: &mut Archive) -> rikka_archive::Result<()> {
    let sizes: Vec<u64> = archive.entries().iter().map(|entry| entry.size()).collect();
    let indices: Vec<usize> = (0..sizes.len()).collect();
    archive.read_each(&indices, &mut |index, reader| {
        let read = std::io::copy(reader, &mut std::io::sink())?;
        assert!(
            read <= sizes[index],
            "{read} bytes from a {}-byte entry",
            sizes[index]
        );
        Ok(())
    })
}

#[test]
fn hostile_cabinets_fail_cleanly() {
    for name in HOSTILE_CABINETS {
        let outcome = Archive::open(fixture(&format!("hostile/{name}")))
            .and_then(|mut archive| read_everything(&mut archive));
        assert!(
            matches!(outcome, Err(Error::Damaged(_) | Error::Unsupported(_))),
            "{name}: {outcome:?}"
        );
    }
}

#[test]
fn mutated_cabinets_never_panic() {
    Property::new().cases(256).check(
        |source: &mut Source| {
            let bytes = std::fs::read(fixture(source.pick(&MUTATED_CABINETS))).unwrap();
            source.mutate(&bytes)
        },
        |bytes| {
            if let Ok(mut archive) = Archive::from_reader(Cursor::new(bytes)) {
                let _ = read_everything(&mut archive);
            }
        },
    );
}

#[test]
fn cabinet_names_cannot_climb_out() {
    let directory = tempfile::tempdir().unwrap();
    let cabinet = stored_cabinet(&[
        (b"C:\\Windows\\rooted.txt", 0, b"rooted"),
        (b"..\\..\\escape.txt", 0, b"pwned"),
    ]);
    let mut archive = Archive::from_reader(Cursor::new(cabinet)).unwrap();
    assert_eq!(archive.entries()[0].name(), "Windows/rooted.txt");

    let out = directory.path().join("a").join("b");
    let result = archive.extract(&out);
    assert!(
        matches!(result, Err(Error::UnsafeEntryPath(_))),
        "{result:?}"
    );
    assert!(!directory.path().join("escape.txt").exists());

    let mut contents = Vec::new();
    archive
        .read_each(&[0], &mut |_, reader| {
            reader.read_to_end(&mut contents)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(contents, b"rooted");
}

#[test]
fn no_entry_name_up_to_five_characters_escapes() {
    entry_names_stay_inside(SHORT);
}

#[test]
fn no_link_target_up_to_five_characters_leaves_the_destination() {
    link_targets_stay_inside(SHORT);
}

fn hostile_zip(path: &Path, name: &str) {
    let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
    writer
        .start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut writer, b"pwned").unwrap();
    writer.finish().unwrap();
}

#[test]
fn rooted_names_extract_inside_destination() {
    for (name, expected) in [
        ("/etc/rikka-test", "etc/rikka-test"),
        ("C:\\Windows\\rikka-test", "Windows/rikka-test"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rooted.zip");
        hostile_zip(&path, name);

        let mut archive = Archive::open(&path).unwrap();
        assert_eq!(archive.entries()[0].name(), expected);

        let out = directory.path().join("out");
        archive.extract(&out).unwrap();
        assert!(out.join(expected).is_file());
    }
}

#[test]
fn rejects_writing_hostile_name() {
    let directory = tempfile::tempdir().unwrap();
    let mut writer = ArchiveWriter::create(directory.path().join("out.zip")).unwrap();

    assert!(matches!(
        writer.add_bytes("../escape.txt", b"nope"),
        Err(Error::UnsafeEntryPath(_))
    ));
    assert!(matches!(
        writer.add_directory("../escape"),
        Err(Error::UnsafeEntryPath(_))
    ));
}

#[test]
fn rejects_symlink_chains_leaving_destination() {
    let chains: [&[(&str, &str)]; 2] = [
        &[("a/b", ".."), ("a/b/evil", "../../elsewhere")],
        &[("up/deep/top", "../.."), ("evil", "up/deep/top/../..")],
    ];
    for chain in chains {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("evil.tar");

        let mut writer =
            ArchiveWriter::create_as(&path, Format::Tar, CreateOptions::new()).unwrap();
        for (name, target) in chain {
            writer.add_symlink(name, target).unwrap();
        }
        writer.finish().unwrap();

        let out = directory.path().join("nested").join("out");
        let result = Archive::open(&path).unwrap().extract(&out);
        assert!(
            matches!(result, Err(Error::UnsafeEntryPath(_))),
            "chain {chain:?} was accepted: {result:?}"
        );
        assert!(
            out.join("evil").symlink_metadata().is_err(),
            "chain {chain:?} left a link leaving the destination"
        );
    }
}

#[test]
fn rejects_entry_below_linked_folder() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("plain.zip");
    hostile_zip(&path, "linked/file.txt");

    let outside = directory.path().join("outside");
    let out = directory.path().join("out");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(&outside, out.join("linked")).unwrap();

    let result = Archive::open(&path).unwrap().extract(&out);
    assert!(
        matches!(result, Err(Error::UnsafeEntryPath(_))),
        "an entry was written through a link: {result:?}"
    );
    assert!(!outside.join("file.txt").exists());
}
