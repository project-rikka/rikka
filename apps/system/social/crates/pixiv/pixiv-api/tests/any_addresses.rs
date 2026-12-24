use pixiv_api::Address;
use rikka_test_property::{Property, Source};

const PIECES: &[&str] = &[
    "users/",
    "tags/",
    "artworks/",
    "novel/",
    "series/",
    "show.php",
    "?id=",
    "12",
    "/",
    "?",
    "&",
    "mode=",
    "daily",
    "ranking.php",
    "content=manga",
    "bookmarks/",
    "manga",
    "%2F",
    "%E7%B5%B5",
    ".",
];

fn address(source: &mut Source) -> String {
    let start = source
        .pick(&[
            "https://www.pixiv.net/",
            "https://www.pixiv.net/en/",
            "pixiv://",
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
