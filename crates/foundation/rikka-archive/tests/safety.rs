use std::fs::File;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rikka_archive::{Archive, ArchiveWriter, CreateOptions, Error, Format};

use crate::sweep::{entry_names_stay_inside, link_targets_stay_inside};

const SHORT: u32 = 5;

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

fn tar_of(path: &Path, fill: impl FnOnce(&mut tar::Builder<File>)) {
    let mut builder = tar::Builder::new(File::create(path).unwrap());
    fill(&mut builder);
    builder.finish().unwrap();
}

fn header(kind: tar::EntryType, mode: u32, size: u64) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(kind);
    header.set_mode(mode);
    header.set_size(size);
    header
}

fn access_of(path: &Path) -> u32 {
    path.symlink_metadata().unwrap().permissions().mode() & 0o7777
}

#[test]
fn hard_links_never_copy_a_link_to_another_folder() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("relinked.tar");
    tar_of(&path, |builder| {
        let mut file = header(tar::EntryType::Regular, 0o644, 4);
        builder
            .append_data(&mut file, "inside", &b"data"[..])
            .unwrap();
        let mut link = header(tar::EntryType::Symlink, 0o777, 0);
        builder
            .append_link(&mut link, "a/b/c/link", "../../../inside")
            .unwrap();
        let mut twin = header(tar::EntryType::Link, 0o644, 0);
        builder.append_link(&mut twin, "twin", "inside").unwrap();
        let mut moved = header(tar::EntryType::Link, 0o777, 0);
        builder
            .append_link(&mut moved, "top", "a/b/c/link")
            .unwrap();
    });

    let out = directory.path().join("nested").join("out");
    let summary = Archive::open(&path).unwrap().extract(&out).unwrap();

    assert_eq!(std::fs::read(out.join("twin")).unwrap(), b"data");
    assert_eq!(std::fs::read(out.join("a/b/c/link")).unwrap(), b"data");
    assert!(out.join("top").symlink_metadata().is_err());
    assert_eq!((summary.links, summary.skipped), (2, 1));
}

#[test]
fn folder_modes_apply_after_their_files_and_special_bits_are_dropped() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("modes.tar");
    tar_of(&path, |builder| {
        let mut folder = header(tar::EntryType::Directory, 0o555, 0);
        builder
            .append_data(&mut folder, "locked/", std::io::empty())
            .unwrap();
        let mut file = header(tar::EntryType::Regular, 0o6755, 4);
        builder
            .append_data(&mut file, "locked/tool", &b"data"[..])
            .unwrap();
    });

    let out = directory.path().join("out");
    Archive::open(&path).unwrap().extract(&out).unwrap();
    let locked = out.join("locked");

    assert_eq!(std::fs::read(locked.join("tool")).unwrap(), b"data");
    assert_eq!(access_of(&locked.join("tool")), 0o755);
    assert_eq!(access_of(&locked), 0o555);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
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
