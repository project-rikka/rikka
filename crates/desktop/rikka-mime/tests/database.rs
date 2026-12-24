use std::path::Path;

use rikka_mime::{Database, MimeType};

const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

fn shared_mime_info(root: &Path) -> Database {
    let mime = root.join("mime");
    std::fs::create_dir_all(&mime).expect("the mime folder");
    std::fs::write(
        mime.join("globs2"),
        "# generated\n\
         50:image/png:*.png\n\
         50:video/mp2t:*.ts\n\
         50:text/vnd.trolltech.linguist:*.ts\n\
         50:text/x-rust:*.rs\n",
    )
    .expect("globs2");
    let mut magic = b"MIME-Magic\0\n[50:image/png]\n>0=\x00\x08".to_vec();
    magic.extend_from_slice(b"\x89PNG\r\n\x1a\n\n[50:video/mp2t]\n>0=\x00\x01G\n");
    std::fs::write(mime.join("magic"), magic).expect("magic");
    std::fs::write(mime.join("aliases"), "image/x-png image/png\n").expect("aliases");
    std::fs::write(mime.join("subclasses"), "text/x-rust text/plain\n").expect("subclasses");
    Database::from_dirs(vec![root.join("missing"), root.to_path_buf()])
}

#[test]
fn files_are_typed_by_name_then_content() {
    let root = tempfile::tempdir().expect("a folder");
    let database = shared_mime_info(root.path());
    let cases: [(&str, &str, &[u8], &str); 5] = [
        (
            "an unambiguous glob decides",
            "plain.png",
            b"not really a png at all",
            "image/png",
        ),
        (
            "magic types an unnamed picture",
            "real.bin",
            PNG_HEAD,
            "image/png",
        ),
        (
            "magic picks among tied globs",
            "stream.ts",
            b"G\x40\x11\x10",
            "video/mp2t",
        ),
        ("an empty file", "empty", b"", MimeType::EMPTY),
        (
            "bytes without a zero are text",
            "nameless",
            b"just words\n",
            MimeType::TEXT,
        ),
    ];
    for (case, name, contents, expected) in cases {
        let path = root.path().join(name);
        std::fs::write(&path, contents).expect("the file");
        assert_eq!(database.for_file(&path).as_str(), expected, "{case}");
    }
    let binary = root.path().join("binary");
    std::fs::write(&binary, b"\x00\x01\x02garbage").expect("the file");
    assert_eq!(database.for_file(&binary).as_str(), MimeType::UNKNOWN);
}

#[test]
fn corrupt_magic_offsets_never_match() {
    let root = tempfile::tempdir().expect("a folder");
    let mime = root.path().join("mime");
    std::fs::create_dir_all(&mime).expect("the mime folder");
    let mut magic = b"MIME-Magic\0\n".to_vec();
    magic.extend_from_slice(b"[90:application/x-far]\n>");
    magic.extend_from_slice((usize::MAX - 1).to_string().as_bytes());
    magic.extend_from_slice(b"=\x00\x01X+4\n");
    magic.extend_from_slice(b"[80:application/x-long]\n>99999999999999999999999=\x00\x01Y\n");
    magic.extend_from_slice(b"[50:image/png]\n>0=\x00\x08\x89PNG\r\n\x1a\n\n");
    std::fs::write(mime.join("magic"), magic).expect("magic");
    let database = Database::from_dirs(vec![root.path().to_path_buf()]);
    let cases: [(&str, &[u8], &str); 3] = [
        (
            "an offset at the end of the address space",
            b"X marks the spot",
            MimeType::TEXT,
        ),
        (
            "an offset too long for a number is not offset zero",
            b"Y not",
            MimeType::TEXT,
        ),
        (
            "rules after corrupt ones still apply",
            PNG_HEAD,
            "image/png",
        ),
    ];
    for (case, head, expected) in cases {
        assert_eq!(database.for_content(head, &[]).as_str(), expected, "{case}");
    }
}

#[test]
fn ancestry_follows_subclasses_and_aliases() {
    let root = tempfile::tempdir().expect("a folder");
    let database = shared_mime_info(root.path());
    let ancestry = |essence: &str| -> Vec<String> {
        database
            .ancestry(&MimeType::parse(essence).expect("a type"))
            .iter()
            .map(ToString::to_string)
            .collect()
    };

    assert_eq!(
        ancestry("text/x-rust"),
        ["text/x-rust", "text/plain", MimeType::UNKNOWN]
    );
    assert_eq!(ancestry("image/x-png"), ["image/png", MimeType::UNKNOWN]);
    assert_eq!(ancestry(MimeType::DIRECTORY), [MimeType::DIRECTORY]);
    assert_eq!(
        ancestry("x-scheme-handler/https"),
        ["x-scheme-handler/https"]
    );
}

#[test]
fn builtin_types_files_without_shared_mime_info() {
    let database = Database::builtin();
    let root = tempfile::tempdir().expect("a folder");
    let model = b"PK\x03\x04\n\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0mimetypeapplication/vnd.rikka.model3d+zip";
    let cases: [(&str, &[u8], &str); 9] = [
        ("dress", model, "application/vnd.rikka.model3d+zip"),
        (
            "avatar.unitypackage",
            b"\x1f\x8b\x08",
            "application/x.unitypackage",
        ),
        ("figure.pmx", b"anything", "model/x.pmx"),
        ("capture", b"HIERARCHY\nROOT Hips", "model/x.bvh"),
        ("avatar.vrm", b"glTF\x02\0\0\0", "model/vrm"),
        (
            "take.rmotion",
            b"{\"format\":\"rikka-motion\"}",
            "model/x.rikka-motion",
        ),
        ("unnamed", PNG_HEAD, "image/png"),
        ("clip", b"\x1a\x45\xdf\xa3\x01", "video/x-matroska"),
        ("sound", b"RIFF\x24\0\0\0WAVEfmt ", "audio/x-wav"),
    ];
    for (name, contents, expected) in cases {
        let path = root.path().join(name);
        std::fs::write(&path, contents).expect("the file");
        assert_eq!(database.for_file(&path).as_str(), expected, "{name}");
    }

    let sounds = database.globs_for("audio/vnd.wave");
    assert_eq!(sounds, ["*.wav"]);
    let figures = database.globs_for("model/gltf-binary");
    for glob in ["*.glb", "*.vrm", "*.vrma"] {
        assert!(figures.contains(&glob.to_owned()), "{figures:?}");
    }
    let videos = database.globs_for("video/*");
    for glob in ["*.mp4", "*.mkv", "*.mov", "*.webm"] {
        assert!(videos.contains(&glob.to_owned()), "{videos:?}");
    }
}

fn rule(indent: usize, offset: usize, value: &[u8], mask: Option<&[u8]>, range: usize) -> Vec<u8> {
    let mut line = Vec::new();
    if indent > 0 {
        line.extend_from_slice(indent.to_string().as_bytes());
    }
    line.extend_from_slice(format!(">{offset}=").as_bytes());
    line.extend_from_slice(
        &u16::try_from(value.len())
            .expect("a short value")
            .to_be_bytes(),
    );
    line.extend_from_slice(value);
    if let Some(mask) = mask {
        line.push(b'&');
        line.extend_from_slice(mask);
    }
    if range > 1 {
        line.extend_from_slice(format!("+{range}").as_bytes());
    }
    line.push(b'\n');
    line
}

fn ruled_database(root: &Path) -> Database {
    let mime = root.join("mime");
    std::fs::create_dir_all(&mime).expect("the mime folder");
    let sections: [(&str, Vec<Vec<u8>>); 6] = [
        (
            "[40:application/x-weak]\n",
            vec![rule(0, 0, b"ST", None, 1)],
        ),
        (
            "[50:application/x-masked]\n",
            vec![rule(0, 0, b"\xab\xc0", Some(b"\xff\xf0"), 1)],
        ),
        (
            "[50:application/x-loose]\n",
            vec![rule(0, 1, b"\x40", Some(b"\xf0"), 3)],
        ),
        (
            "[60:application/x-ranged]\n",
            vec![rule(0, 2, b"needle", None, 5)],
        ),
        (
            "[70:application/x-child]\n",
            vec![
                rule(0, 0, b"ab", None, 1),
                rule(1, 4, b"X", None, 2),
                rule(1, 8, b"Z", None, 1),
            ],
        ),
        (
            "[90:application/x-strong]\n",
            vec![rule(0, 0, b"STRONG", None, 1)],
        ),
    ];
    let mut magic = b"MIME-Magic\0\n".to_vec();
    for (header, rules) in sections {
        magic.extend_from_slice(header.as_bytes());
        magic.extend(rules.into_iter().flatten());
    }
    std::fs::write(mime.join("magic"), magic).expect("magic");
    Database::from_dirs(vec![root.to_path_buf()])
}

#[test]
fn magic_rules_match_at_every_allowed_place() {
    let root = tempfile::tempdir().expect("a folder");
    let database = ruled_database(root.path());
    let cases: [(&str, &[u8], &str); 16] = [
        (
            "a range starts at its offset",
            b"..needle",
            "application/x-ranged",
        ),
        (
            "a range ends at its last start",
            b"......needle",
            "application/x-ranged",
        ),
        ("past the range", b".......needle", MimeType::TEXT),
        ("before the offset", b".needle", MimeType::TEXT),
        ("a value cut short", b"......needl", MimeType::TEXT),
        (
            "masked bits are ignored",
            b"\xab\xc5",
            "application/x-masked",
        ),
        ("unmasked bits decide", b"\xab\xd5\x00", MimeType::UNKNOWN),
        (
            "a masked range reaches its end",
            b"\x00\x00\x00\x4f",
            "application/x-loose",
        ),
        (
            "a masked range starts at its offset",
            b"\x00\x41\x00",
            "application/x-loose",
        ),
        (
            "past a masked range",
            b"\x00\x00\x00\x00\x4f",
            MimeType::UNKNOWN,
        ),
        ("a child in its range", b"ab..X", "application/x-child"),
        (
            "a child at the end of its range",
            b"ab...X",
            "application/x-child",
        ),
        ("another child", b"ab......Z", "application/x-child"),
        ("a parent without a child", b"ab......", MimeType::TEXT),
        (
            "the stronger section wins",
            b"STRONG",
            "application/x-strong",
        ),
        ("a weaker section alone", b"STRUTS", "application/x-weak"),
    ];
    for (case, head, expected) in cases {
        assert_eq!(database.for_content(head, &[]).as_str(), expected, "{case}");
    }
}

#[test]
fn named_candidates_meet_content() {
    let root = tempfile::tempdir().expect("a folder");
    let database = ruled_database(root.path());
    let named = |essence: &str| vec![MimeType::parse(essence).expect("a type")];
    let cases: [(&str, &[u8], &str, &str); 4] = [
        (
            "a matching candidate beats stronger content",
            b"STRONG",
            "application/x-weak",
            "application/x-weak",
        ),
        (
            "strong content overrules another name",
            b"STRONG",
            "text/x-other",
            "application/x-strong",
        ),
        (
            "weak content yields to the name",
            b"STRUTS",
            "text/x-other",
            "text/x-other",
        ),
        (
            "no content keeps the name",
            b"plain words",
            "text/x-other",
            "text/x-other",
        ),
    ];
    for (case, head, candidate, expected) in cases {
        assert_eq!(
            database.for_content(head, &named(candidate)).as_str(),
            expected,
            "{case}"
        );
    }
}

#[test]
fn repeated_data_folders_count_once() {
    let root = tempfile::tempdir().expect("a folder");
    shared_mime_info(root.path());
    let database = Database::from_dirs(vec![root.path().to_path_buf(), root.path().to_path_buf()]);
    let tied: Vec<String> = database
        .for_name(Path::new("stream.ts"))
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(tied, ["video/mp2t", "text/vnd.trolltech.linguist"]);
    assert_eq!(database.for_content(PNG_HEAD, &[]).as_str(), "image/png");
}
