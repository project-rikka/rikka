use twitter_core::{ListId, TweetId};
use twitter_web::Address;

#[test]
fn x_addresses_are_read() {
    let cases = [
        ("https://x.com/home", Some(Address::Home)),
        ("https://twitter.com", Some(Address::Home)),
        (
            "https://x.com/rikka/status/123?s=20",
            Some(Address::Status(TweetId::new(123))),
        ),
        (
            "https://mobile.twitter.com/i/web/status/9",
            Some(Address::Status(TweetId::new(9))),
        ),
        (
            "https://x.com/search?q=rikka+os%21&src=typed",
            Some(Address::Search("rikka os!".to_owned())),
        ),
        (
            "https://x.com/hashtag/rust",
            Some(Address::Search("#rust".to_owned())),
        ),
        ("https://x.com/i/bookmarks", Some(Address::Bookmarks)),
        (
            "https://x.com/i/lists/77",
            Some(Address::List(ListId::new(77))),
        ),
        (
            "https://x.com/messages/1-2",
            Some(Address::Chat("1-2".to_owned())),
        ),
        ("https://x.com/messages/compose", Some(Address::Messages)),
        (
            "https://x.com/intent/post?text=hello&url=https%3A%2F%2Fyoutu.be%2Fa",
            Some(Address::Post("hello https://youtu.be/a".to_owned())),
        ),
        (
            "https://www.x.com/Rikka_OS",
            Some(Address::Profile("Rikka_OS".to_owned())),
        ),
        (
            "https://x.com/rikka/lists",
            Some(Address::Lists("rikka".to_owned())),
        ),
        ("https://x.com/settings/profile", None),
        ("https://x.com/rikka/status/abc", None),
        ("https://example.com/home", None),
        ("x.com/home", None),
    ];
    for (url, expected) in cases {
        assert_eq!(Address::parse(url), expected, "{url}");
    }
}

#[test]
fn addresses_round_trip() {
    let addresses = [
        Address::Home,
        Address::Explore,
        Address::Search("rikka os & friends".to_owned()),
        Address::Notifications,
        Address::Messages,
        Address::Chat("1-2".to_owned()),
        Address::Bookmarks,
        Address::List(ListId::new(5)),
        Address::Status(TweetId::new(42)),
        Address::Profile("rikka".to_owned()),
        Address::Lists("rikka".to_owned()),
        Address::Post("see https://youtu.be/a".to_owned()),
    ];
    for address in addresses {
        assert_eq!(
            Address::parse(&address.url()),
            Some(address.clone()),
            "{address:?}"
        );
    }
}
