use rikka_nix::{Document, Expr, Module};
use settings_declared::{Declared, declare_changes, declared_in, hiding};

use crate::support::{Folders, id, put};

#[test]
fn changes_are_declared_under_the_users_settings_and_read_back() {
    let folders = Folders::new();
    put(
        folders.user.path(),
        "rikka.windows",
        "layout = \"tiling\"\ngap = 8\nrecent = [\"a\"]\n",
    );
    put(
        folders.user.path(),
        "rikka.displays",
        "dell-u2720q-1a2b-scale = 2.0\n",
    );
    let survey = folders.survey();

    let mut document = Module::Settings.blank();
    let declared = declare_changes(&mut document, "alice", &survey).unwrap();
    assert_eq!(
        declared, 2,
        "values equal to the default and machine state are not declared"
    );
    let text = document.to_string();
    rikka_test_nixfmt::assert_formatted(&text);
    assert!(
        text.contains("\"rikka.windows\""),
        "domains are quoted attribute names: {text}"
    );

    let read = Document::parse(&text).unwrap();
    let mut found = declared_in(&read, "alice", &survey).unwrap();
    found.sort_by(|left, right| left.id.cmp(&right.id));
    assert_eq!(
        found,
        [
            Declared {
                id: id("rikka.displays", "dell-u2720q-1a2b-scale"),
                value: Expr::Float(2.0),
            },
            Declared {
                id: id("rikka.windows", "layout"),
                value: Expr::String("tiling".to_owned()),
            },
        ],
        "values keep their kind"
    );
    assert!(declared_in(&read, "bob", &survey).unwrap().is_empty());
}

#[test]
fn only_declarations_in_effect_hide_behind_the_users_changes() {
    let folders = Folders::new();
    put(folders.person.path(), "rikka.windows", "gap = 4\n");
    put(
        folders.user.path(),
        "rikka.windows",
        "gap = 12\nlayout = \"tiling\"\n",
    );
    let survey = folders.survey();
    let declared = [
        Declared {
            id: id("rikka.windows", "gap"),
            value: Expr::Int(4),
        },
        Declared {
            id: id("rikka.windows", "layout"),
            value: Expr::String("floating".to_owned()),
        },
    ];

    let hidden: Vec<_> = hiding(&survey, &declared).collect();
    assert_eq!(hidden, [&id("rikka.windows", "gap")]);
}
