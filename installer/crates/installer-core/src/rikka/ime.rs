use rikka_nix_edit::{Expr, Set};
use rikka_nixos_layout::Packages;
use rikka_nixos_layout::input::{ADDONS, ADDONS_OPTION, Addon};

use crate::{answers::Answers, locale::Locale};

const AUTOSTART: [&str; 5] = [
    "systemd",
    "user",
    "units",
    "app-org.fcitx.Fcitx5@autostart.service",
    "enable",
];

pub(crate) const SOURCES: [&str; 4] = ["rikka", "settings", "rikka.ime", "sources"];

pub(crate) const LAYOUT: &str = "layout";
pub(crate) const VARIANT: &str = "variant";
pub(crate) const ENGINE: &str = "engine";

const SUGGESTED: [(&str, &str); 7] = [
    ("ja", "fcitx5-mozc"),
    ("zh_CN", "qt6Packages.fcitx5-chinese-addons"),
    ("zh_SG", "qt6Packages.fcitx5-chinese-addons"),
    ("zh_TW", "fcitx5-chewing"),
    ("zh_HK", "fcitx5-chewing"),
    ("ko", "fcitx5-hangul"),
    ("vi", "qt6Packages.fcitx5-unikey"),
];

pub(crate) fn body(answers: &Answers) -> Set {
    let set = Set::new()
        .bind("i18n.inputMethod.enable", true)
        .bind("i18n.inputMethod.type", "fcitx5")
        .bind("i18n.inputMethod.fcitx5.waylandFrontend", true);
    let set = match answers.addons.is_empty() {
        true => set,
        false => set.bind(ADDONS_OPTION, Packages::new(&answers.addons)),
    };
    set.bind(SOURCES, Expr::list(sources(answers)))
        .bind(AUTOSTART, false)
}

#[must_use]
pub fn suggested_addons(locale: &Locale) -> Vec<String> {
    SUGGESTED
        .iter()
        .filter(|(prefix, _)| locale.name.starts_with(prefix))
        .map(|(_, package)| (*package).to_owned())
        .collect()
}

pub fn offered_input_methods() -> impl Iterator<Item = &'static Addon> {
    ADDONS.iter().filter(|addon| addon.method.is_some())
}

fn sources(answers: &Answers) -> Vec<Set> {
    let keyboard = answers.keyboard;
    let plain = keyboard
        .layouts()
        .into_iter()
        .map(|(layout, variant)| source(layout, variant));
    let composing = answers
        .input_methods()
        .filter_map(|addon| addon.method.as_ref())
        .map(|method| source(keyboard.layout, keyboard.variant).bind(ENGINE, method.id));
    plain.chain(composing).collect()
}

fn source(layout: &str, variant: &str) -> Set {
    let set = Set::new().bind(LAYOUT, layout);
    match variant.is_empty() {
        true => set,
        false => set.bind(VARIANT, variant),
    }
}
