use rikka_nixos_layout::input::{self, StartupKeyboard};

use crate::locale::Locale;

const LATIN_LAYOUT: &str = "us";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub label: &'static str,
    pub layout: &'static str,
    pub variant: &'static str,
    locales: &'static [&'static str],
}

impl Keyboard {
    #[must_use]
    pub fn find(label: &str) -> Option<&'static Keyboard> {
        KEYBOARDS.iter().find(|keyboard| keyboard.label == label)
    }

    #[must_use]
    pub fn for_locale(locale: &Locale) -> &'static Keyboard {
        KEYBOARDS
            .iter()
            .find(|keyboard| {
                keyboard
                    .locales
                    .iter()
                    .any(|prefix| locale.name.starts_with(prefix))
            })
            .unwrap_or(&KEYBOARDS[0])
    }

    #[must_use]
    pub fn named(layout: &str, variant: &str) -> Option<&'static Keyboard> {
        KEYBOARDS
            .iter()
            .find(|keyboard| keyboard.layout == layout && keyboard.variant == variant)
    }

    #[must_use]
    pub fn is_latin(&self) -> bool {
        input::is_latin(self.layout, self.variant)
    }

    #[must_use]
    pub fn startup(&self) -> StartupKeyboard {
        StartupKeyboard::first_latin(self.layouts())
    }

    #[must_use]
    pub fn layouts(&self) -> Vec<(&'static str, &'static str)> {
        match self.is_latin() {
            true => vec![(self.layout, self.variant)],
            false => vec![(LATIN_LAYOUT, ""), (self.layout, self.variant)],
        }
    }
}

const fn latin(
    label: &'static str,
    layout: &'static str,
    variant: &'static str,
    locales: &'static [&'static str],
) -> Keyboard {
    Keyboard {
        label,
        layout,
        variant,
        locales,
    }
}

const fn native(
    label: &'static str,
    layout: &'static str,
    locales: &'static [&'static str],
) -> Keyboard {
    Keyboard {
        label,
        layout,
        variant: "",
        locales,
    }
}

pub static KEYBOARDS: &[Keyboard] = &[
    latin("English (US)", "us", "", &[]),
    latin("English (US, international)", "us", "intl", &[]),
    latin("English (US, Dvorak)", "us", "dvorak", &[]),
    latin("English (US, Colemak)", "us", "colemak", &[]),
    latin("English (UK)", "gb", "", &["en_GB"]),
    latin("Japanese (JIS 106)", "jp", "", &["ja"]),
    latin("Korean (101/104)", "kr", "kr104", &["ko"]),
    latin("German", "de", "", &["de"]),
    latin("German (Switzerland)", "ch", "de", &[]),
    latin("French", "fr", "", &["fr"]),
    latin("French (BEPO)", "fr", "bepo", &[]),
    latin("French (Canada)", "ca", "", &[]),
    latin("Spanish", "es", "", &["es"]),
    latin("Spanish (Latin America)", "latam", "", &[]),
    latin("Portuguese (Brazil, ABNT2)", "br", "", &["pt_BR"]),
    latin("Portuguese (Portugal)", "pt", "", &["pt_PT"]),
    latin("Italian", "it", "", &["it"]),
    latin("Dutch", "nl", "", &[]),
    latin("Norwegian", "no", "", &["nb", "nn"]),
    latin("Swedish", "se", "", &["sv"]),
    latin("Danish", "dk", "", &["da"]),
    latin("Finnish", "fi", "", &["fi"]),
    latin("Polish", "pl", "", &["pl"]),
    latin("Czech", "cz", "", &["cs"]),
    latin("Hungarian", "hu", "", &["hu"]),
    latin("Turkish (Q)", "tr", "", &["tr"]),
    native("Russian", "ru", &["ru"]),
    native("Ukrainian", "ua", &["uk"]),
    native("Greek", "gr", &["el"]),
    native("Arabic", "ara", &["ar"]),
    native("Hebrew", "il", &["he"]),
    native("Thai", "th", &["th"]),
];
