use std::sync::Arc;

use files_vfs::{ListOptions, Vfs};
use rikka_mime::{Database, MimeType};

use crate::support::Sandbox;

const CROWDED: usize = 700;
const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

#[test]
fn crowded_folders_list_every_entry_once_typed() {
    let sandbox = Sandbox::new("crowded");
    let mut expected = Vec::new();
    for index in 0..CROWDED {
        let (name, mime) = match index % 3 {
            0 => {
                let name = format!("note-{index:03}");
                sandbox.file(&name, b"plain words\n");
                (name, MimeType::TEXT)
            }
            1 => {
                let name = format!("picture-{index:03}");
                sandbox.file(&name, PNG_HEAD);
                (name, "image/png")
            }
            _ => {
                let name = format!("folder-{index:03}");
                sandbox.dir(&name);
                (name, MimeType::DIRECTORY)
            }
        };
        expected.push((name, mime.to_owned()));
    }
    sandbox.file(".dotted", b"hidden");
    expected.sort();
    let vfs = Vfs::new(Arc::new(Database::builtin()));

    let listed = vfs
        .list(&sandbox.at(""), ListOptions::default())
        .expect("the folder listed");

    let mut found: Vec<(String, String)> = listed
        .into_iter()
        .map(|entry| (entry.name, entry.mime.as_str().to_owned()))
        .collect();
    found.sort();
    assert_eq!(found, expected);
}
