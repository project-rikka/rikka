use rikka_omnibox::{SearchEngines, UrlDisplay, classify, copy_text, display_host};
use rikka_test_property::Property;
use url::Url;

const PIECES: &[&str] = &[
    "https://",
    "http://",
    "file://",
    "www.",
    "example.com",
    "例え.jp",
    "xn--",
    "localhost",
    ":8080",
    "/",
    "?",
    "#",
    "%",
    "%E3%81",
    "@",
    ":",
    ".",
    " ",
    "g ",
    "~",
    "~/",
    "[::1]",
    "127.0.0.1",
    "\u{202e}",
    "co.jp",
];

#[test]
fn any_input_is_classified_and_shown() {
    let engines = SearchEngines::builtin();
    let property = Property::new().cases(4096);
    property.check(
        |source| source.text_of(PIECES, 0..=8),
        |text| {
            let classified = classify(&text, &engines);
            let _ = (classified.search(), classified.suggestion_terms());
            let _ = display_host(&text);
            let typed = Url::parse(&text).ok();
            let gone = classified
                .destination()
                .map(|destination| destination.url().clone());
            for url in typed.into_iter().chain(gone) {
                for shown in [UrlDisplay::steady(&url), UrlDisplay::full(&url)] {
                    for range in shown.host().into_iter().chain(shown.domain()) {
                        assert!(shown.text().get(range).is_some(), "{shown:?}");
                    }
                    let whole = 0..shown.text().len();
                    let copied = copy_text(&url, shown.text(), whole);
                    assert_eq!(Url::parse(&copied), Url::parse(url.as_str()), "{shown:?}");
                }
            }
        },
    );
}
