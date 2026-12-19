use fanbox_api::{Address, PostId};

#[test]
fn fanbox_addresses_parse() {
    let post = |creator: Option<&str>, id: &str| Address::Post {
        creator: creator.map(str::to_owned),
        id: PostId(id.to_owned()),
    };
    let cases = [
        ("https://www.fanbox.cc/", Address::Home),
        ("https://www.fanbox.cc/home/supporting", Address::Supporting),
        (
            "https://www.fanbox.cc/creators/following",
            Address::Creators,
        ),
        (
            "https://www.fanbox.cc/notifications",
            Address::Notifications,
        ),
        (
            "https://www.fanbox.cc/@artist",
            Address::Creator("artist".to_owned()),
        ),
        (
            "https://www.fanbox.cc/@artist/plans",
            Address::Plans("artist".to_owned()),
        ),
        (
            "https://www.fanbox.cc/@artist/posts/12345",
            post(Some("artist"), "12345"),
        ),
        (
            "https://artist.fanbox.cc/",
            Address::Creator("artist".to_owned()),
        ),
        (
            "https://artist.fanbox.cc/posts/777",
            post(Some("artist"), "777"),
        ),
        ("https://www.fanbox.cc/posts/42", post(None, "42")),
    ];
    for (text, expected) in cases {
        assert_eq!(Address::parse(text), Some(expected), "{text}");
    }
    for foreign in [
        "https://api.fanbox.cc/post.info?postId=1",
        "https://downloads.fanbox.cc/images/post/1/a.jpeg",
        "https://www.fanbox.cc/@artist/posts/abc",
        "https://www.pixiv.net/artworks/1",
    ] {
        assert_eq!(Address::parse(foreign), None, "{foreign}");
    }
}

#[test]
fn fanbox_addresses_round_trip() {
    for address in [
        Address::Home,
        Address::Supporting,
        Address::Creators,
        Address::Discover,
        Address::Search("絵 描き".to_owned()),
        Address::Notifications,
        Address::Creator("a".to_owned()),
        Address::Plans("a".to_owned()),
        Address::Post {
            creator: Some("a".to_owned()),
            id: PostId("1".to_owned()),
        },
    ] {
        assert_eq!(Address::parse(&address.url()), Some(address.clone()));
    }
}
