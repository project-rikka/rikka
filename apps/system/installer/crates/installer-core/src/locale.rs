#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locale {
    pub name: &'static str,
    pub label: &'static str,
    pub english: bool,
    pub zone: &'static str,
}

impl Locale {
    #[must_use]
    pub fn find(name: &str) -> Option<&'static Locale> {
        LOCALES.iter().find(|locale| locale.name == name)
    }

    #[must_use]
    pub fn language_tag(&self) -> String {
        let code = self.name.split('.').next().unwrap_or(self.name);
        code.replace('_', "-")
    }
}

macro_rules! locales {
    ($(($name:literal, $label:literal, $english:literal, $zone:literal)),* $(,)?) => {
        pub static LOCALES: &[Locale] = &[
            $(Locale { name: $name, label: $label, english: $english, zone: $zone }),*
        ];
    };
}

locales![
    (
        "en_US.UTF-8",
        "English (United States)",
        true,
        "America/New_York"
    ),
    (
        "en_GB.UTF-8",
        "English (United Kingdom)",
        true,
        "Europe/London"
    ),
    ("ja_JP.UTF-8", "Japanese (Japan)", false, "Asia/Tokyo"),
    (
        "zh_CN.UTF-8",
        "Chinese (Simplified, China)",
        false,
        "Asia/Shanghai"
    ),
    (
        "zh_TW.UTF-8",
        "Chinese (Traditional, Taiwan)",
        false,
        "Asia/Taipei"
    ),
    ("ko_KR.UTF-8", "Korean (South Korea)", false, "Asia/Seoul"),
    ("de_DE.UTF-8", "German (Germany)", false, "Europe/Berlin"),
    ("fr_FR.UTF-8", "French (France)", false, "Europe/Paris"),
    ("es_ES.UTF-8", "Spanish (Spain)", false, "Europe/Madrid"),
    (
        "pt_BR.UTF-8",
        "Portuguese (Brazil)",
        false,
        "America/Sao_Paulo"
    ),
    ("it_IT.UTF-8", "Italian (Italy)", false, "Europe/Rome"),
    (
        "nl_NL.UTF-8",
        "Dutch (Netherlands)",
        false,
        "Europe/Amsterdam"
    ),
    ("pl_PL.UTF-8", "Polish (Poland)", false, "Europe/Warsaw"),
    ("ru_RU.UTF-8", "Russian (Russia)", false, "Europe/Moscow"),
    ("uk_UA.UTF-8", "Ukrainian (Ukraine)", false, "Europe/Kyiv"),
    ("tr_TR.UTF-8", "Turkish (Turkey)", false, "Europe/Istanbul"),
    ("sv_SE.UTF-8", "Swedish (Sweden)", false, "Europe/Stockholm"),
    (
        "nb_NO.UTF-8",
        "Norwegian Bokmal (Norway)",
        false,
        "Europe/Oslo"
    ),
    (
        "da_DK.UTF-8",
        "Danish (Denmark)",
        false,
        "Europe/Copenhagen"
    ),
    ("fi_FI.UTF-8", "Finnish (Finland)", false, "Europe/Helsinki"),
    ("cs_CZ.UTF-8", "Czech (Czechia)", false, "Europe/Prague"),
    (
        "hu_HU.UTF-8",
        "Hungarian (Hungary)",
        false,
        "Europe/Budapest"
    ),
    (
        "id_ID.UTF-8",
        "Indonesian (Indonesia)",
        false,
        "Asia/Jakarta"
    ),
    (
        "vi_VN.UTF-8",
        "Vietnamese (Vietnam)",
        false,
        "Asia/Ho_Chi_Minh"
    ),
    ("th_TH.UTF-8", "Thai (Thailand)", false, "Asia/Bangkok"),
    ("ar_EG.UTF-8", "Arabic (Egypt)", false, "Africa/Cairo"),
    ("he_IL.UTF-8", "Hebrew (Israel)", false, "Asia/Jerusalem"),
    ("hi_IN.UTF-8", "Hindi (India)", false, "Asia/Kolkata"),
];
