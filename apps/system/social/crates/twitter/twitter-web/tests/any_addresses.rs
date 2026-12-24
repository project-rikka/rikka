use rikka_test_property::{Property, Source};
use twitter_web::Address;

const PIECES: &[&str] = &[
    "i/",
    "status/",
    "lists/",
    "messages/",
    "hashtag/",
    "search?q=",
    "intent/post?text=",
    "&url=",
    "12",
    "/",
    "?",
    "&",
    "+",
    "%2F",
    "%E7%B5%B5",
    "name",
    "#",
    "home",
];

fn address(source: &mut Source) -> String {
    let start = source
        .pick(&[
            "https://x.com/",
            "https://twitter.com/",
            "https://www.x.com/",
        ])
        .to_owned();
    start + &source.text_of(PIECES, 0..=6)
}

#[test]
fn any_address_leads_to_the_same_place_once_written() {
    Property::new().cases(4096).check(address, |text| {
        if let Some(address) = Address::parse(&text) {
            let url = address.url();
            assert_eq!(Address::parse(&url), Some(address), "{url}");
        }
    });
}
