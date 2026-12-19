use rikka_languages::Language;

const CHINESE: &str = "zh";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Guess {
    Written(Language),
    Unknown,
    Wordless,
}

impl Guess {
    #[must_use]
    pub fn of_text(text: &str) -> Guess {
        if !text.chars().any(char::is_alphabetic) {
            return Guess::Wordless;
        }
        rikka_translate::detect(text, None).map_or(Guess::Unknown, Guess::Written)
    }

    #[must_use]
    pub fn is_foreign_to(self, target: Language) -> bool {
        match self {
            Guess::Written(language) => !same_language(language, target),
            Guess::Unknown => true,
            Guess::Wordless => false,
        }
    }
}

#[must_use]
pub fn same_language(one: Language, other: Language) -> bool {
    let primary = |language: Language| language.tag().split('-').next().unwrap_or_default();
    let shared = primary(one);
    shared == primary(other) && (shared != CHINESE || one == other)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Offer {
    Nothing,
    Translate,
    ShowTranslation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Decision {
    Original(Offer),
    Translation,
}

impl Decision {
    #[must_use]
    pub fn new(guess: Guess, target: Language, automatic: bool, toggled: bool) -> Decision {
        if guess == Guess::Wordless {
            return Decision::Original(Offer::Nothing);
        }
        let foreign = guess.is_foreign_to(target);
        let by_default = automatic && foreign;
        match (by_default != toggled, by_default, foreign) {
            (true, _, _) => Decision::Translation,
            (false, true, _) => Decision::Original(Offer::ShowTranslation),
            (false, false, true) => Decision::Original(Offer::Translate),
            (false, false, false) => Decision::Original(Offer::Nothing),
        }
    }
}
