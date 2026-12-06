use rikka_nix_edit::{Document, Result, Set};

pub const ADDONS_OPTION: &str = "i18n.inputMethod.fcitx5.addons";

const XKB_LAYOUT: &str = "services.xserver.xkb.layout";
const XKB_VARIANT: &str = "services.xserver.xkb.variant";
const CONSOLE_FROM_XKB: &str = "console.useXkbConfig";
const CONSOLE_EARLY: &str = "console.earlySetup";
const CONSOLE_KEY_MAP: &str = "console.keyMap";

const LATIN_FALLBACK: &str = "us";
const LATIN_VARIANT: &str = "latin";
const NATIVE_SCRIPT_LAYOUTS: [&str; 31] = [
    "af", "am", "ara", "bd", "bg", "bt", "by", "et", "ge", "gr", "il", "in", "iq", "ir", "kg",
    "kh", "kz", "la", "lk", "mk", "mm", "mn", "mv", "np", "pk", "rs", "ru", "sy", "th", "tj", "ua",
];

#[must_use]
pub fn is_latin(layout: &str, variant: &str) -> bool {
    !NATIVE_SCRIPT_LAYOUTS.contains(&layout) || variant.contains(LATIN_VARIANT)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Method {
    pub id: &'static str,
    pub name: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Addon {
    pub slug: &'static str,
    pub package: &'static str,
    pub title: &'static str,
    pub method: Option<Method>,
}

impl Addon {
    #[must_use]
    pub fn providing(engine: &str) -> Option<&'static Addon> {
        ADDONS.iter().find(|addon| {
            addon
                .method
                .as_ref()
                .is_some_and(|method| method.id == engine)
        })
    }

    #[must_use]
    pub fn packaged(package: &str) -> Option<&'static Addon> {
        ADDONS.iter().find(|addon| addon.package == package)
    }
}

const fn method(
    slug: &'static str,
    package: &'static str,
    title: &'static str,
    id: &'static str,
    name: &'static str,
) -> Addon {
    Addon {
        slug,
        package,
        title,
        method: Some(Method { id, name }),
    }
}

const fn collection(slug: &'static str, package: &'static str, title: &'static str) -> Addon {
    Addon {
        slug,
        package,
        title,
        method: None,
    }
}

pub static ADDONS: [Addon; 13] = [
    method("mozc", "fcitx5-mozc", "Japanese — Mozc", "mozc", "Mozc"),
    method(
        "anthy",
        "fcitx5-anthy",
        "Japanese — Anthy",
        "anthy",
        "Anthy",
    ),
    method("skk", "fcitx5-skk", "Japanese — SKK", "skk", "SKK"),
    method(
        "chinese",
        "qt6Packages.fcitx5-chinese-addons",
        "Chinese — Pinyin",
        "pinyin",
        "Pinyin",
    ),
    method(
        "chewing",
        "fcitx5-chewing",
        "Chinese — Chewing",
        "chewing",
        "Chewing",
    ),
    method(
        "mcbopomofo",
        "fcitx5-mcbopomofo",
        "Chinese — McBopomofo",
        "mcbopomofo",
        "McBopomofo",
    ),
    method("rime", "fcitx5-rime", "Rime", "rime", "Rime"),
    method(
        "hangul",
        "fcitx5-hangul",
        "Korean — Hangul",
        "hangul",
        "Hangul",
    ),
    method(
        "unikey",
        "qt6Packages.fcitx5-unikey",
        "Vietnamese — Unikey",
        "unikey",
        "Unikey",
    ),
    method(
        "bamboo",
        "fcitx5-bamboo",
        "Vietnamese — Bamboo",
        "bamboo",
        "Bamboo",
    ),
    collection(
        "table-extra",
        "fcitx5-table-extra",
        "Chinese — Cangjie, Boshiamy and other tables",
    ),
    collection(
        "table-other",
        "fcitx5-table-other",
        "Other languages — tables",
    ),
    collection("m17n", "fcitx5-m17n", "Other languages — m17n"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupKeyboard {
    pub layout: String,
    pub variant: String,
}

impl StartupKeyboard {
    #[must_use]
    pub fn new(layout: impl Into<String>, variant: impl Into<String>) -> Self {
        Self {
            layout: layout.into(),
            variant: variant.into(),
        }
    }

    pub fn first_latin<'a>(layouts: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        layouts
            .into_iter()
            .find(|(layout, variant)| is_latin(layout, variant))
            .map_or_else(
                || Self::new(LATIN_FALLBACK, ""),
                |(layout, variant)| Self::new(layout, variant),
            )
    }

    pub fn read(system: &Document) -> Result<Option<Self>> {
        let Some(layout) = system.get::<String>(XKB_LAYOUT)? else {
            return Ok(None);
        };
        let variant = system.get::<String>(XKB_VARIANT)?.unwrap_or_default();
        Ok(Some(Self { layout, variant }))
    }

    pub fn is_declared_in(&self, system: &Document) -> Result<bool> {
        Ok(Self::read(system)?.as_ref() == Some(self)
            && system.get::<bool>(CONSOLE_FROM_XKB)? == Some(true)
            && system.get::<bool>(CONSOLE_EARLY)? == Some(true)
            && system.get::<String>(CONSOLE_KEY_MAP)?.is_none())
    }

    pub fn write(&self, system: &mut Document) -> Result<()> {
        let mut written = system.clone();
        written.set(XKB_LAYOUT, self.layout.as_str())?;
        match self.variant.is_empty() {
            true => written.remove(XKB_VARIANT)?,
            false => written.set(XKB_VARIANT, self.variant.as_str())?,
        }
        written.remove(CONSOLE_KEY_MAP)?;
        written.set(CONSOLE_FROM_XKB, true)?;
        written.set(CONSOLE_EARLY, true)?;
        *system = written;
        Ok(())
    }

    #[must_use]
    pub fn bind(&self, set: Set) -> Set {
        let set = set.bind(XKB_LAYOUT, self.layout.as_str());
        let set = match self.variant.is_empty() {
            true => set,
            false => set.bind(XKB_VARIANT, self.variant.as_str()),
        };
        set.bind(CONSOLE_FROM_XKB, true).bind(CONSOLE_EARLY, true)
    }
}
