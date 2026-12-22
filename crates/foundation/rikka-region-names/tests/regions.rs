use rikka_region_names::{Error, RegionNames};

#[test]
fn regions_are_named_in_the_locale_language() {
    let cases = [
        ("en", "JP", Some("Japan")),
        ("en", "jp", Some("Japan")),
        ("ja", "JP", Some("日本")),
        ("zh-Hans", "DE", Some("德国")),
        ("en", "ZZZ", None),
        ("en", "", None),
    ];
    for (tag, code, name) in cases {
        let names = RegionNames::new(tag).expect("compiled data covers every locale");
        assert_eq!(names.of(code), name, "{tag} {code}");
    }
}

#[test]
fn malformed_locale_is_refused() {
    assert_eq!(
        RegionNames::new("not a locale").err(),
        Some(Error::InvalidLocale("not a locale".to_owned()))
    );
}
