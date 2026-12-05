use windows_library::{Rejection, Snapshot};

use crate::support::{Fixture, Link, Place};

const FOO: &str = "C:\\Program Files\\Foo\\foo.exe";

struct Case {
    name: &'static str,
    target: &'static str,
    arguments: &'static str,
    installed: bool,
    expected: Option<Rejection>,
}

const fn case(
    name: &'static str,
    target: &'static str,
    arguments: &'static str,
    expected: Option<Rejection>,
) -> Case {
    Case {
        name,
        target,
        arguments,
        installed: true,
        expected,
    }
}

#[test]
fn rules_table() {
    let cases = [
        case("Foo", FOO, "", None),
        case("Don't Starve Together", FOO, "-console", None),
        case("Removed Dungeon", FOO, "", None),
        case("Helpful Hamster", FOO, "", None),
        case("Support Squad", FOO, "", None),
        case("Play Online", FOO, "", None),
        case("Foo Config", FOO, "", None),
        case("Uninstall Foo", FOO, "", Some(Rejection::Uninstaller)),
        case("UNINSTALL", FOO, "", Some(Rejection::Uninstaller)),
        case("Foo Uninstaller", FOO, "", Some(Rejection::Uninstaller)),
        case("Remove Foo", FOO, "", Some(Rejection::Uninstaller)),
        case("Foo deinstallieren", FOO, "", Some(Rejection::Uninstaller)),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\unins000.exe",
            "",
            Some(Rejection::Uninstaller),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\uninstall.exe",
            "",
            Some(Rejection::Uninstaller),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\Uninst.exe",
            "",
            Some(Rejection::Uninstaller),
        ),
        case("Readme", FOO, "", Some(Rejection::Documentation)),
        case("Foo README", FOO, "", Some(Rejection::Documentation)),
        case("Read Me First", FOO, "", Some(Rejection::Documentation)),
        case("Foo Manual", FOO, "", Some(Rejection::Documentation)),
        case("Foo Help", FOO, "", Some(Rejection::Documentation)),
        case("Release Notes", FOO, "", Some(Rejection::Documentation)),
        case("Foo License", FOO, "", Some(Rejection::Documentation)),
        case("Foo Website", FOO, "", Some(Rejection::Documentation)),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\readme.txt",
            "",
            Some(Rejection::Documentation),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\foo.chm",
            "",
            Some(Rejection::Documentation),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\manual.PDF",
            "",
            Some(Rejection::Documentation),
        ),
        case("Foo", FOO, "manual.pdf", Some(Rejection::Documentation)),
        case(
            "Foo",
            FOO,
            "\"C:\\Program Files\\Foo\\help.chm\"",
            Some(Rejection::Documentation),
        ),
        case("Foo", FOO, "http://foo.example/", Some(Rejection::Link)),
        case(
            "Foo",
            FOO,
            "-open https://foo.example/",
            Some(Rejection::Link),
        ),
        case("Foo", FOO, "www.foo.example", Some(Rejection::Link)),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\foo.url",
            "",
            Some(Rejection::Link),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\index.html",
            "",
            Some(Rejection::Link),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\setup.msi",
            "",
            Some(Rejection::NotProgram),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\run.bat",
            "",
            Some(Rejection::NotProgram),
        ),
        case(
            "Foo",
            "C:\\Program Files\\Foo\\foo.dll",
            "",
            Some(Rejection::NotProgram),
        ),
        Case {
            installed: false,
            ..case(
                "Foo",
                "C:\\Program Files\\Foo",
                "",
                Some(Rejection::NotProgram),
            )
        },
        case(
            "Notepad",
            "C:\\windows\\system32\\notepad.exe",
            "",
            Some(Rejection::System),
        ),
        case(
            "Registry",
            "C:\\WINDOWS\\regedit.exe",
            "",
            Some(Rejection::System),
        ),
        case(
            "Start",
            "C:\\windows\\command\\start.exe",
            "/Unix foo.desktop",
            Some(Rejection::System),
        ),
        case(
            "Winecfg",
            "%SystemRoot%\\system32\\winecfg.exe",
            "",
            Some(Rejection::System),
        ),
        Case {
            installed: false,
            ..case(
                "Foo",
                "C:\\Program Files\\Foo\\gone.exe",
                "",
                Some(Rejection::Missing),
            )
        },
        Case {
            installed: false,
            ..case(
                "Uninstall Gone",
                "C:\\Program Files\\Foo\\gone.exe",
                "",
                Some(Rejection::Uninstaller),
            )
        },
        Case {
            installed: false,
            ..case("Foo", "%NOWHERE%\\foo.exe", "", Some(Rejection::Unresolved))
        },
        Case {
            installed: false,
            ..case(
                "Foo",
                "Q:\\no\\drive\\foo.exe",
                "",
                Some(Rejection::Unresolved),
            )
        },
    ];
    for case in cases {
        let fixture = Fixture::new();
        if case.installed {
            fixture.install(&case.target.replace("%SystemRoot%", "C:\\windows"));
        }
        fixture.shortcut(
            Place::CommonStartMenu,
            &format!("{}.lnk", case.name),
            &Link::to(case.target).arguments(case.arguments),
        );
        let detection = Snapshot::take(&fixture.prefix)
            .unwrap()
            .detect(&fixture.prefix);
        let outcome = match (detection.candidates.len(), detection.skipped.as_slice()) {
            (1, []) => None,
            (0, [skipped]) => Some(skipped.rejection),
            other => panic!("{} {}: {other:?}", case.name, case.target),
        };
        assert_eq!(outcome, case.expected, "{} -> {}", case.name, case.target);
    }
}

#[test]
fn shortcut_without_target_is_unresolved() {
    let fixture = Fixture::new();
    fixture.shortcut(
        Place::CommonStartMenu,
        "Nothing.lnk",
        &Link::without_target(),
    );
    let detection = Snapshot::take(&fixture.prefix)
        .unwrap()
        .detect(&fixture.prefix);
    assert!(detection.candidates.is_empty());
    assert_eq!(detection.skipped[0].rejection, Rejection::Unresolved);
}

#[test]
fn damaged_shortcut_is_unreadable() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.shortcut_bytes(
        Place::CommonStartMenu,
        "Broken.lnk",
        b"definitely not a link",
    );
    fixture.shortcut(Place::CommonStartMenu, "Foo.lnk", &Link::to(FOO));
    let detection = Snapshot::take(&fixture.prefix)
        .unwrap()
        .detect(&fixture.prefix);
    assert_eq!(detection.candidates.len(), 1);
    assert_eq!(detection.skipped.len(), 1);
    assert_eq!(detection.skipped[0].rejection, Rejection::Unreadable);
}
