use std::path::Path;

use rikka_test_property::{Property, check};
use rikka_xdg::{DesktopEntry, DesktopFile, Exec, KeyFile, Target};

const PIECES: [&str; 24] = [
    "[Desktop Entry]\n",
    "Type=Application\n",
    "Name=",
    "Name[ja]=",
    "Exec=",
    "MimeType=",
    "\"",
    "\\",
    "\\\\",
    "%f",
    "%F",
    "%u",
    "%",
    "%%",
    "$",
    "`",
    ";",
    "=",
    "[",
    "]",
    "#",
    "\n",
    " ",
    "app",
];

#[test]
fn any_text_reads_as_an_entry_or_not_at_all() {
    let locales = ["ja_JP".to_owned(), "ja".to_owned()];
    let property = Property::new().cases(2048);
    property.check(
        |source| source.text_of(&PIECES, 0..=24),
        |text| {
            let _ = KeyFile::parse(&text);
            let _ = Exec::words(&text);
            let whole = format!("[Desktop Entry]\nType=Application\nName=x\n{text}");
            if let Some(entry) = DesktopEntry::parse("x", Path::new("/x.desktop"), &whole, &locales)
            {
                let _ = entry.program();
                let _ = entry.command_lines(&[Target {
                    path: "/a b".to_owned(),
                    uri: "file:///a%20b".to_owned(),
                }]);
            }
        },
    );
}

#[test]
fn any_arguments_survive_being_written() {
    check(
        |source| source.vec(1..=5, |source| source.string(1..=12)),
        |arguments| {
            let program: Vec<String> = std::iter::once("app".to_owned())
                .chain(arguments.iter().map(|argument| {
                    argument
                        .chars()
                        .filter(|letter| !letter.is_control())
                        .collect()
                }))
                .collect();
            let written = DesktopFile::new("x", &program).to_string();
            let entry = DesktopEntry::parse("x", Path::new("/x.desktop"), &written, &[])
                .expect("a written entry reads");
            assert_eq!(
                entry.command().as_deref(),
                Some(program.as_slice()),
                "{written}"
            );
        },
    );
}
