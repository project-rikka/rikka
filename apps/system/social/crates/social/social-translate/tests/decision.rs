use rikka_languages::Language;
use social_translate::{Decision, Guess, Offer, same_language};

fn language(tag: &str) -> Language {
    Language::lookup(tag).expect("known language")
}

#[test]
fn decisions_follow_language_setting_and_toggle() {
    let japanese = language("ja");
    let english = Guess::Written(language("en"));
    let native = Guess::Written(japanese);
    let cases = [
        (english, true, false, Decision::Translation),
        (
            english,
            true,
            true,
            Decision::Original(Offer::ShowTranslation),
        ),
        (english, false, false, Decision::Original(Offer::Translate)),
        (english, false, true, Decision::Translation),
        (Guess::Unknown, true, false, Decision::Translation),
        (
            Guess::Unknown,
            false,
            false,
            Decision::Original(Offer::Translate),
        ),
        (native, true, false, Decision::Original(Offer::Nothing)),
        (native, false, true, Decision::Translation),
        (
            Guess::Wordless,
            true,
            true,
            Decision::Original(Offer::Nothing),
        ),
    ];
    for (guess, automatic, toggled, expected) in cases {
        assert_eq!(
            Decision::new(guess, japanese, automatic, toggled),
            expected,
            "{guess:?} automatic={automatic} toggled={toggled}"
        );
    }
}

#[test]
fn languages_match_by_primary_subtag_except_chinese_scripts() {
    assert!(same_language(language("pt"), language("pt-PT")));
    assert!(same_language(language("en"), language("en")));
    assert!(!same_language(language("zh-Hans"), language("zh-Hant")));
    assert!(!same_language(language("ja"), language("en")));
}
