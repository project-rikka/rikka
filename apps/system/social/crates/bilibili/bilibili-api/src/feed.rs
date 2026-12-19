use serde_json::Value;

use crate::dynamic::Dynamic;
use crate::error::Result;
use crate::ids::{Bvid, FolderId, Mid};
use crate::json::Fields;
use crate::live::LiveRoom;
use crate::request::{API, APP, DYNAMIC_FEATURES, DYNAMIC_SITE, LIVE, LIVE_SITE, Request, SPACE};
use crate::user::{SpaceOrder, UserCard};
use crate::video::Video;

const RECOMMENDED_PAGE: &str = "12";
const POPULAR_PAGE: &str = "20";
const LIVE_PAGE: &str = "30";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    All,
    Animation,
    Music,
    Dance,
    Gaming,
    Knowledge,
    Technology,
    Sports,
    Cars,
    Life,
    Food,
    Animals,
    Kichiku,
    Fashion,
    Entertainment,
    Film,
}

impl Zone {
    pub const ALL: [Zone; 16] = [
        Zone::All,
        Zone::Animation,
        Zone::Music,
        Zone::Dance,
        Zone::Gaming,
        Zone::Knowledge,
        Zone::Technology,
        Zone::Sports,
        Zone::Cars,
        Zone::Life,
        Zone::Food,
        Zone::Animals,
        Zone::Kichiku,
        Zone::Fashion,
        Zone::Entertainment,
        Zone::Film,
    ];

    #[must_use]
    pub fn rid(self) -> u32 {
        match self {
            Zone::All => 0,
            Zone::Animation => 1,
            Zone::Music => 3,
            Zone::Dance => 129,
            Zone::Gaming => 4,
            Zone::Knowledge => 36,
            Zone::Technology => 188,
            Zone::Sports => 234,
            Zone::Cars => 223,
            Zone::Life => 160,
            Zone::Food => 211,
            Zone::Animals => 217,
            Zone::Kichiku => 119,
            Zone::Fashion => 155,
            Zone::Entertainment => 5,
            Zone::Film => 181,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchKind {
    #[default]
    Videos,
    Users,
    Live,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchOrder {
    #[default]
    Relevance,
    Views,
    Newest,
    Danmaku,
    Favorites,
}

impl SearchOrder {
    pub const ALL: [SearchOrder; 5] = [
        SearchOrder::Relevance,
        SearchOrder::Views,
        SearchOrder::Newest,
        SearchOrder::Danmaku,
        SearchOrder::Favorites,
    ];

    fn name(self) -> &'static str {
        match self {
            SearchOrder::Relevance => "totalrank",
            SearchOrder::Views => "click",
            SearchOrder::Newest => "pubdate",
            SearchOrder::Danmaku => "dm",
            SearchOrder::Favorites => "stow",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Recommended,
    Popular,
    Ranking(Zone),
    Search {
        query: String,
        kind: SearchKind,
        order: SearchOrder,
    },
    SpaceVideos {
        mid: Mid,
        order: SpaceOrder,
    },
    SpaceDynamics(Mid),
    Favorites(FolderId),
    WatchLater,
    History,
    Related(Bvid),
    Followings(Mid),
    LiveRecommended,
    LiveFollowing,
    Dynamics,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Cursor {
    Page(u32),
    Offset(String),
    History { max: u64, view_at: i64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Video(Video),
    User(UserCard),
    Live(LiveRoom),
    Dynamic(Box<Dynamic>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub next: Option<Cursor>,
}

impl Source {
    #[must_use]
    pub fn needs_account(&self) -> bool {
        matches!(
            self,
            Source::Favorites(_)
                | Source::WatchLater
                | Source::History
                | Source::LiveFollowing
                | Source::Dynamics
        )
    }

    fn page(cursor: Option<&Cursor>) -> u32 {
        match cursor {
            Some(Cursor::Page(page)) => *page,
            _ => 1,
        }
    }

    #[must_use]
    pub fn request(&self, cursor: Option<&Cursor>) -> Request {
        let page = Source::page(cursor);
        let offset = match cursor {
            Some(Cursor::Offset(offset)) => offset.as_str(),
            _ => "",
        };
        match self {
            Source::Recommended => Request::get(API, "/x/web-interface/wbi/index/top/feed/rcmd")
                .query(&[
                    ("version", "1"),
                    ("feed_version", "V8"),
                    ("homepage_ver", "1"),
                    ("ps", RECOMMENDED_PAGE),
                    ("fresh_type", "4"),
                    ("web_location", "1430650"),
                ])
                .param("fresh_idx", page)
                .param("fresh_idx_1h", page)
                .param("brush", page)
                .wbi(),
            Source::Popular => Request::get(API, "/x/web-interface/popular")
                .query(&[("ps", POPULAR_PAGE), ("web_location", "333.934")])
                .param("pn", page),
            Source::Ranking(zone) => Request::get(API, "/x/web-interface/ranking/v2")
                .param("rid", zone.rid())
                .query(&[("type", "all"), ("web_location", "333.934")])
                .wbi(),
            Source::Search { query, kind, order } => {
                let request = Request::get(API, "/x/web-interface/wbi/search/type")
                    .param("keyword", query)
                    .param("page", page)
                    .query(&[("web_location", "1430654")])
                    .risky()
                    .referer(crate::address::Address::Search(query.clone()).url());
                match kind {
                    SearchKind::Videos => request
                        .query(&[("search_type", "video")])
                        .param("order", order.name()),
                    SearchKind::Users => request.query(&[("search_type", "bili_user")]),
                    SearchKind::Live => request.query(&[("search_type", "live_room")]),
                }
            }
            Source::SpaceVideos { mid, order } => {
                let request = Request::get(APP, "/x/v2/space/archive/cursor")
                    .param("vmid", mid)
                    .param("order", order.name())
                    .query(&[("ps", "20"), ("qn", "80")])
                    .app();
                match cursor {
                    Some(Cursor::Offset(aid)) => request.param("aid", aid),
                    _ => request,
                }
            }
            Source::SpaceDynamics(mid) => Request::get(API, "/x/polymer/web-dynamic/v1/feed/space")
                .param("host_mid", mid)
                .param("offset", offset)
                .query(&[
                    ("timezone_offset", "-480"),
                    ("features", DYNAMIC_FEATURES),
                    ("platform", "web"),
                    ("web_location", "333.1387"),
                ])
                .risky()
                .referer(format!("{SPACE}{mid}/dynamic")),
            Source::Favorites(folder) => Request::get(API, "/x/v3/fav/resource/list")
                .param("media_id", folder)
                .param("pn", page)
                .query(&[
                    ("ps", "20"),
                    ("order", "mtime"),
                    ("type", "0"),
                    ("tid", "0"),
                    ("platform", "web"),
                    ("web_location", "333.1387"),
                ]),
            Source::WatchLater => Request::get(API, "/x/v2/history/toview/web")
                .param("pn", page)
                .query(&[
                    ("ps", "20"),
                    ("viewed", "0"),
                    ("key", ""),
                    ("asc", "false"),
                    ("need_split", "true"),
                    ("web_location", "333.881"),
                ]),
            Source::History => {
                let request = Request::get(API, "/x/web-interface/history/cursor").query(&[
                    ("ps", "20"),
                    ("type", "archive"),
                    ("business", "archive"),
                ]);
                match cursor {
                    Some(Cursor::History { max, view_at }) => {
                        request.param("max", max).param("view_at", view_at)
                    }
                    _ => request,
                }
            }
            Source::Related(bvid) => {
                Request::get(API, "/x/web-interface/archive/related").param("bvid", bvid)
            }
            Source::Followings(mid) => Request::get(API, "/x/relation/followings")
                .param("vmid", mid)
                .param("pn", page)
                .query(&[("ps", "50"), ("order", "desc"), ("order_type", "attention")]),
            Source::LiveRecommended => {
                Request::get(LIVE, "/xlive/web-interface/v1/second/getUserRecommend")
                    .param("page", page)
                    .query(&[("page_size", LIVE_PAGE), ("platform", "web")])
                    .referer(LIVE_SITE)
            }
            Source::LiveFollowing => Request::get(LIVE, "/xlive/web-ucenter/user/following")
                .param("page", page)
                .query(&[
                    ("page_size", "10"),
                    ("ignoreRecord", "1"),
                    ("hit_ab", "true"),
                ])
                .referer(LIVE_SITE),
            Source::Dynamics => Request::get(API, "/x/polymer/web-dynamic/v1/feed/all")
                .param("offset", offset)
                .query(&[
                    ("type", "all"),
                    ("timezone_offset", "-480"),
                    ("platform", "web"),
                    ("features", DYNAMIC_FEATURES),
                    ("web_location", "333.1365"),
                ])
                .referer(DYNAMIC_SITE),
        }
    }

    pub fn parse(&self, value: &Value, cursor: Option<&Cursor>) -> Result<Listing> {
        let page = Source::page(cursor);
        let next_page = |more: bool| more.then_some(Cursor::Page(page + 1));
        let videos = |items: &[Value], parse: fn(&Value) -> Option<Video>| -> Vec<Entry> {
            items.iter().filter_map(parse).map(Entry::Video).collect()
        };
        Ok(match self {
            Source::Recommended => {
                let entries: Vec<Entry> = value
                    .items("item")
                    .iter()
                    .filter(|item| item.text("goto") == "av")
                    .filter_map(Video::from_archive)
                    .map(Entry::Video)
                    .collect();
                let more = !entries.is_empty();
                Listing {
                    entries,
                    next: next_page(more),
                }
            }
            Source::Popular => Listing {
                entries: videos(value.items("list"), Video::from_archive),
                next: next_page(!value.flag("no_more")),
            },
            Source::Ranking(_) => Listing {
                entries: videos(value.items("list"), Video::from_archive),
                next: None,
            },
            Source::Search { kind, .. } => {
                let results = value.items("result");
                let entries: Vec<Entry> = match kind {
                    SearchKind::Videos => results
                        .iter()
                        .filter_map(Video::from_search)
                        .map(Entry::Video)
                        .collect(),
                    SearchKind::Users => results
                        .iter()
                        .filter_map(UserCard::from_search)
                        .map(Entry::User)
                        .collect(),
                    SearchKind::Live => results
                        .iter()
                        .filter_map(LiveRoom::from_card)
                        .map(Entry::Live)
                        .collect(),
                };
                Listing {
                    entries,
                    next: next_page(u64::from(page) < value.number("numPages")),
                }
            }
            Source::SpaceVideos { .. } => {
                let items = value.items("item");
                let entries = videos(items, Video::from_space);
                let last = items
                    .last()
                    .map(|item| item.text("param"))
                    .filter(|aid| !aid.is_empty());
                Listing {
                    entries,
                    next: last.filter(|_| value.flag("has_next")).map(Cursor::Offset),
                }
            }
            Source::SpaceDynamics(_) | Source::Dynamics => {
                let (items, next) = Dynamic::page(value);
                Listing {
                    entries: items
                        .into_iter()
                        .map(|item| Entry::Dynamic(Box::new(item)))
                        .collect(),
                    next: next.map(Cursor::Offset),
                }
            }
            Source::Favorites(_) => Listing {
                entries: videos(value.items("medias"), Video::from_favorite),
                next: next_page(value.flag("has_more")),
            },
            Source::WatchLater => {
                let entries = videos(value.items("list"), Video::from_archive);
                let seen = (u64::from(page) - 1) * 20 + entries.len() as u64;
                Listing {
                    next: next_page(!entries.is_empty() && seen < value.number("count")),
                    entries,
                }
            }
            Source::History => {
                let cursor = value.at("cursor");
                let entries = videos(value.items("list"), Video::from_history);
                let max = cursor.number("max");
                Listing {
                    next: (max > 0 && !value.items("list").is_empty()).then(|| Cursor::History {
                        max,
                        view_at: cursor.signed("view_at"),
                    }),
                    entries,
                }
            }
            Source::Related(_) => Listing {
                entries: value
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Video::from_archive)
                    .map(Entry::Video)
                    .collect(),
                next: None,
            },
            Source::Followings(_) => {
                let entries: Vec<Entry> = value
                    .items("list")
                    .iter()
                    .filter_map(UserCard::from_relation)
                    .map(Entry::User)
                    .collect();
                let more = !entries.is_empty() && u64::from(page) * 50 < value.number("total");
                Listing {
                    entries,
                    next: next_page(more),
                }
            }
            Source::LiveRecommended => {
                let entries: Vec<Entry> = value
                    .items("list")
                    .iter()
                    .filter_map(LiveRoom::from_card)
                    .map(Entry::Live)
                    .collect();
                let more = !entries.is_empty()
                    && value.get("has_more").is_none_or(|_| value.flag("has_more"));
                Listing {
                    entries,
                    next: next_page(more),
                }
            }
            Source::LiveFollowing => {
                let entries: Vec<Entry> = value
                    .items("list")
                    .iter()
                    .filter_map(LiveRoom::from_card)
                    .map(Entry::Live)
                    .collect();
                Listing {
                    next: next_page(u64::from(page) < value.number("totalPage")),
                    entries,
                }
            }
        })
    }
}
