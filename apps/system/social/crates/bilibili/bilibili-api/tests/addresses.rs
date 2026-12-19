use std::time::Duration;

use bilibili_api::{Address, Bvid, FolderId, Mid, RoomId};

fn video(id: &str, part: Option<u32>, at: Option<u64>) -> Address {
    Address::Video {
        bvid: Bvid::parse(id).expect("a valid BV id"),
        part,
        at: at.map(Duration::from_secs),
    }
}

#[test]
fn links_parse_to_addresses() {
    let cases = [
        ("https://www.bilibili.com/", Some(Address::Home)),
        (
            "https://www.bilibili.com/video/BV17x411w7KC/",
            Some(video("BV17x411w7KC", None, None)),
        ),
        (
            "https://m.bilibili.com/video/av170001",
            Some(video("BV17x411w7KC", None, None)),
        ),
        (
            "https://www.bilibili.com/video/BV17x411w7KC?p=3&t=95",
            Some(video("BV17x411w7KC", Some(3), Some(95))),
        ),
        (
            "https://www.bilibili.com/v/popular/all",
            Some(Address::Popular),
        ),
        (
            "https://www.bilibili.com/v/popular/rank/all",
            Some(Address::Ranking),
        ),
        (
            "https://www.bilibili.com/list/watchlater?bvid=BV17x411w7KC",
            Some(video("BV17x411w7KC", None, None)),
        ),
        (
            "https://www.bilibili.com/opus/915341342331797504",
            Some(Address::Dynamic("915341342331797504".to_owned())),
        ),
        (
            "https://space.bilibili.com/2/dynamic",
            Some(Address::User(Mid::new(2))),
        ),
        (
            "https://space.bilibili.com/2/favlist?fid=12345",
            Some(Address::Favorites(Some(FolderId::new(12345)))),
        ),
        (
            "https://live.bilibili.com/21452505?broadcast_type=0",
            Some(Address::Room(RoomId::new(21452505))),
        ),
        ("https://live.bilibili.com/", Some(Address::Live)),
        (
            "https://t.bilibili.com/915341342331797504",
            Some(Address::Dynamic("915341342331797504".to_owned())),
        ),
        (
            "https://search.bilibili.com/all?keyword=%E5%8E%9F%E7%A5%9E",
            Some(Address::Search("原神".to_owned())),
        ),
        (
            "https://message.bilibili.com/#/whisper/mid208259",
            Some(Address::Chat(Mid::new(208259))),
        ),
        (
            "https://message.bilibili.com/#/reply",
            Some(Address::Notifications),
        ),
        (
            "https://b23.tv/AbCdEf1",
            Some(Address::Short("AbCdEf1".to_owned())),
        ),
        (
            "bilibili://video/170001",
            Some(video("BV17x411w7KC", None, None)),
        ),
        ("https://www.youtube.com/watch?v=x", None),
        ("ftp://www.bilibili.com/video/BV17x411w7KC", None),
    ];
    for (url, expected) in cases {
        assert_eq!(Address::parse(url), expected, "{url}");
    }
}

#[test]
fn addresses_round_trip_through_urls() {
    let addresses = [
        Address::Home,
        Address::Popular,
        Address::Ranking,
        Address::Live,
        Address::Dynamics,
        video("BV17x411w7KC", Some(2), Some(30)),
        Address::User(Mid::new(2)),
        Address::Room(RoomId::new(1017)),
        Address::Dynamic("915341342331797504".to_owned()),
        Address::Search("a b&c".to_owned()),
        Address::WatchLater,
        Address::History,
        Address::Favorites(Some(FolderId::new(9))),
        Address::Favorites(None),
        Address::Messages,
        Address::Chat(Mid::new(7)),
        Address::Notifications,
    ];
    for address in addresses {
        assert_eq!(
            Address::parse(&address.url()),
            Some(address.clone()),
            "{}",
            address.url()
        );
    }
}
