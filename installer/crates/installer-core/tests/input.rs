use installer_core::{Addon, Answers, Keyboard, LOCALES, Locale, offered_input_methods};
use rikka_nix_edit::{Document, Set};
use rikka_nixos_layout::input::StartupKeyboard;

use crate::support::{answers, file, generated};

const SOURCES: [&str; 4] = ["rikka", "settings", "rikka.ime", "sources"];

fn module(answers: &Answers, name: &str) -> Document {
    Document::parse(file(&generated(answers), name)).expect("output should parse as Nix")
}

fn sources(ime: &Document) -> Vec<Vec<(String, String)>> {
    ime.get::<Vec<Set>>(SOURCES)
        .expect("sources read")
        .expect("sources are declared")
        .iter()
        .map(|source| {
            source
                .entries()
                .iter()
                .filter_map(|entry| match entry {
                    rikka_nix_edit::Entry::Binding { path, value } => Some((
                        path.segments().join("."),
                        value.as_str().unwrap_or_default().to_owned(),
                    )),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn pairs(source: &[(&str, &str)]) -> Vec<(String, String)> {
    source
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn keyboard_and_input_methods_become_the_desktop_input_sources() {
    let japanese = answers();
    let system = module(&japanese, "rikka/system.nix");
    let ime = module(&japanese, "rikka/ime.nix");

    assert!(
        StartupKeyboard::new("jp", "")
            .is_declared_in(&system)
            .unwrap()
    );
    assert_eq!(system.get::<String>("console.keyMap").unwrap(), None);
    assert_eq!(
        sources(&ime),
        [
            pairs(&[("layout", "jp")]),
            pairs(&[("layout", "jp"), ("engine", "mozc")]),
        ]
    );
    assert_eq!(
        ime.get::<rikka_nixos_layout::Packages>("i18n.inputMethod.fcitx5.addons")
            .unwrap()
            .expect("addons are declared")
            .names()
            .collect::<Vec<_>>(),
        ["fcitx5-mozc"]
    );
}

#[test]
fn native_script_keyboards_start_in_latin_and_add_their_layout() {
    let russian = Answers {
        keyboard: Keyboard::find("Russian").expect("entry should be in the catalog"),
        addons: Vec::new(),
        ..answers()
    };
    let system = module(&russian, "rikka/system.nix");
    let ime = module(&russian, "rikka/ime.nix");

    assert!(
        StartupKeyboard::new("us", "")
            .is_declared_in(&system)
            .unwrap()
    );
    assert_eq!(
        sources(&ime),
        [pairs(&[("layout", "us")]), pairs(&[("layout", "ru")])]
    );
    assert_eq!(
        ime.get::<rikka_nixos_layout::Packages>("i18n.inputMethod.fcitx5.addons")
            .unwrap(),
        None
    );
    rikka_test_nixfmt::assert_formatted(file(&generated(&russian), "rikka/ime.nix"));
}

#[test]
fn locale_suggests_its_keyboard_and_input_method() {
    let mut chosen = Answers::default();
    chosen.choose_locale(Locale::find("ko_KR.UTF-8").unwrap());
    assert_eq!(chosen.keyboard.layout, "kr");
    assert_eq!(
        chosen
            .input_methods()
            .filter_map(|addon| addon.method.as_ref())
            .map(|method| method.id)
            .collect::<Vec<_>>(),
        ["hangul"]
    );

    chosen.choose_input_method(Addon::packaged("fcitx5-mozc").unwrap(), true);
    chosen.choose_input_method(Addon::packaged("fcitx5-hangul").unwrap(), false);
    chosen.choose_locale(Locale::find("ko_KR.UTF-8").unwrap());
    assert_eq!(
        chosen.addons,
        ["fcitx5-mozc"],
        "the same locale keeps choices"
    );

    chosen.choose_locale(Locale::find("de_DE.UTF-8").unwrap());
    assert_eq!(chosen.keyboard.layout, "de");
    assert!(chosen.addons.is_empty());
}

#[test]
fn every_suggestion_is_an_offered_input_method() {
    let offered: Vec<&str> = offered_input_methods().map(|addon| addon.package).collect();
    for locale in LOCALES {
        for package in installer_core::suggested_addons(locale) {
            assert!(
                offered.contains(&package.as_str()),
                "{} → {package}",
                locale.name
            );
        }
    }
}
