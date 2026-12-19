use pixiv_api::{Address, Chart, IllustId, NovelId, SeriesId, UserId, Work};

#[test]
fn pixiv_addresses_parse() {
    let cases = [
        (
            "https://www.pixiv.net/artworks/123",
            Address::Illust(IllustId::new(123)),
        ),
        (
            "https://www.pixiv.net/en/artworks/123?p=2",
            Address::Illust(IllustId::new(123)),
        ),
        (
            "https://www.pixiv.net/member_illust.php?mode=medium&illust_id=9",
            Address::Illust(IllustId::new(9)),
        ),
        ("pixiv://illusts/77", Address::Illust(IllustId::new(77))),
        ("pixiv://users/5", Address::User(UserId::new(5))),
        ("pixiv://novels/6", Address::Novel(NovelId::new(6))),
        (
            "https://www.pixiv.net/novel/show.php?id=4001",
            Address::Novel(NovelId::new(4001)),
        ),
        (
            "https://www.pixiv.net/novel/series/77",
            Address::NovelSeries(SeriesId::new(77)),
        ),
        (
            "https://www.pixiv.net/user/7/series/55",
            Address::IllustSeries {
                user: UserId::new(7),
                series: SeriesId::new(55),
            },
        ),
        (
            "https://www.pixiv.net/users/7",
            Address::User(UserId::new(7)),
        ),
        (
            "https://www.pixiv.net/member.php?id=7",
            Address::User(UserId::new(7)),
        ),
        (
            "https://www.pixiv.net/users/7/manga",
            Address::UserWorks {
                user: UserId::new(7),
                work: Work::Manga,
            },
        ),
        (
            "https://www.pixiv.net/users/7/bookmarks/novels",
            Address::UserBookmarks {
                user: UserId::new(7),
                work: Work::Novel,
            },
        ),
        (
            "https://www.pixiv.net/bookmark_new_illust.php",
            Address::Following(Work::Illust),
        ),
        (
            "https://www.pixiv.net/ranking.php?mode=weekly_r18&content=manga",
            Address::Ranking {
                work: Work::Manga,
                chart: Chart::WeeklyAdult,
            },
        ),
        (
            "https://www.pixiv.net/novel/ranking.php?mode=week_rookie",
            Address::Ranking {
                work: Work::Novel,
                chart: Chart::Rookie,
            },
        ),
        (
            "https://www.pixiv.net/tags/%E6%98%9F%E7%A9%BA/novels",
            Address::Search {
                word: "星空".to_owned(),
                work: Work::Novel,
            },
        ),
        (
            "https://www.pixiv.net/notify_all.php",
            Address::Notifications,
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(Address::parse(text), Some(expected), "{text}");
    }
    for foreign in [
        "https://example.com/artworks/1",
        "https://www.fanbox.cc/@a",
        "nonsense",
    ] {
        assert_eq!(Address::parse(foreign), None, "{foreign}");
    }
}

#[test]
fn addresses_round_trip_through_urls() {
    let addresses = [
        Address::Home(Work::Manga),
        Address::Illust(IllustId::new(1)),
        Address::Novel(NovelId::new(2)),
        Address::NovelSeries(SeriesId::new(3)),
        Address::IllustSeries {
            user: UserId::new(4),
            series: SeriesId::new(5),
        },
        Address::User(UserId::new(6)),
        Address::UserWorks {
            user: UserId::new(6),
            work: Work::Novel,
        },
        Address::UserBookmarks {
            user: UserId::new(6),
            work: Work::Illust,
        },
        Address::Following(Work::Novel),
        Address::Search {
            word: "a b/c+d".to_owned(),
            work: Work::Manga,
        },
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
    for work in Work::ALL {
        for chart in Chart::of(work) {
            let address = Address::Ranking { work, chart };
            assert_eq!(
                Address::parse(&address.url()),
                Some(address.clone()),
                "{}",
                address.url()
            );
        }
    }
}
