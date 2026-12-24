use bilibili_api::Address;
use rikka_test_property::{Property, Source};

const PIECES: &[&str] = &[
    "video/",
    "BV17x411w7KC",
    "av170001",
    "?p=",
    "&t=",
    "12",
    "/",
    "?",
    "&",
    "keyword=",
    "all",
    "favlist",
    "#/whisper",
    "mid",
    "%2F",
    "%E7%B5%B5",
    ".",
];

fn address(source: &mut Source) -> String {
    let start = source
        .pick(&[
            "https://www.bilibili.com/",
            "https://m.bilibili.com/",
            "https://search.bilibili.com/",
            "https://space.bilibili.com/",
            "https://live.bilibili.com/",
            "https://t.bilibili.com/",
            "https://message.bilibili.com/",
            "https://b23.tv/",
            "bilibili://",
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
