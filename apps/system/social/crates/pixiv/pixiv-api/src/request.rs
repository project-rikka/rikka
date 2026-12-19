use jiff::civil::Date;
use url::Url;

use crate::ids::{CommentId, IllustId, NotificationId, NovelId, SeriesId, UserId};
use crate::model::Visibility;
use crate::page::Cursor;
use crate::work::{Chart, Search, Work};

pub(crate) const API: &str = "https://app-api.pixiv.net";
const FILTER: (&str, &str) = ("filter", "for_ios");
const NOVEL_VIEWER: &str = "20221031_ai";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub form: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    Illust(IllustId),
    Novel(NovelId),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Speech {
    Text(String),
    Stamp(u64),
}

impl Request {
    fn get(path: &str, query: &[(&str, &str)]) -> Request {
        let mut url = Url::parse(API).expect("the pixiv API address is valid");
        url.set_path(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Request {
            method: Method::Get,
            url: url.into(),
            form: Vec::new(),
        }
    }

    fn post(path: &str, form: &[(&str, &str)]) -> Request {
        Request {
            method: Method::Post,
            url: format!("{API}{path}"),
            form: form
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[must_use]
    pub fn next(cursor: &Cursor) -> Request {
        Request {
            method: Method::Get,
            url: cursor.0.clone(),
            form: Vec::new(),
        }
    }

    #[must_use]
    pub fn recommended(work: Work) -> Request {
        match work {
            Work::Illust => Request::get(
                "/v1/illust/recommended",
                &[
                    FILTER,
                    ("include_ranking_illusts", "true"),
                    ("include_privacy_policy", "true"),
                ],
            ),
            Work::Manga => Request::get(
                "/v1/manga/recommended",
                &[
                    FILTER,
                    ("include_ranking_illusts", "true"),
                    ("include_privacy_policy", "true"),
                ],
            ),
            Work::Novel => Request::get(
                "/v1/novel/recommended",
                &[
                    FILTER,
                    ("include_ranking_novels", "true"),
                    ("include_privacy_policy", "true"),
                ],
            ),
        }
    }

    #[must_use]
    pub fn following(work: Work, visibility: Option<Visibility>) -> Request {
        let restrict = visibility.map_or("all", Visibility::code);
        match work {
            Work::Novel => Request::get("/v1/novel/follow", &[("restrict", restrict)]),
            Work::Illust | Work::Manga => {
                Request::get("/v2/illust/follow", &[("restrict", restrict)])
            }
        }
    }

    #[must_use]
    pub fn ranking(work: Work, chart: Chart, date: Option<Date>) -> Request {
        let mode = chart.mode(work).unwrap_or("day");
        let date = date.map(|date| date.strftime("%Y-%m-%d").to_string());
        let mut query = vec![FILTER, ("mode", mode)];
        if let Some(date) = &date {
            query.push(("date", date));
        }
        let path = match work {
            Work::Novel => "/v1/novel/ranking",
            Work::Illust | Work::Manga => "/v1/illust/ranking",
        };
        Request::get(path, &query)
    }

    #[must_use]
    pub fn latest(work: Work) -> Request {
        match work {
            Work::Illust => Request::get("/v1/illust/new", &[FILTER, ("content_type", "illust")]),
            Work::Manga => Request::get("/v1/illust/new", &[FILTER, ("content_type", "manga")]),
            Work::Novel => Request::get("/v1/novel/new", &[]),
        }
    }

    #[must_use]
    pub fn search(search: &Search) -> Request {
        let mut query = vec![
            FILTER,
            ("word", search.word.as_str()),
            ("search_target", search.matching.code()),
            ("sort", search.sort.code()),
            ("merge_plain_keyword_results", "true"),
            ("include_translated_tag_results", "true"),
            ("search_ai_type", if search.hide_ai { "1" } else { "0" }),
        ];
        if let Some(duration) = search.span.code() {
            query.push(("duration", duration));
        }
        let path = match search.work {
            Work::Novel => "/v1/search/novel",
            Work::Illust | Work::Manga => "/v1/search/illust",
        };
        Request::get(path, &query)
    }

    #[must_use]
    pub fn search_users(word: &str) -> Request {
        Request::get("/v1/search/user", &[FILTER, ("word", word)])
    }

    #[must_use]
    pub fn autocomplete(word: &str) -> Request {
        Request::get(
            "/v2/search/autocomplete",
            &[("merge_plain_keyword_results", "true"), ("word", word)],
        )
    }

    #[must_use]
    pub fn trending(work: Work) -> Request {
        match work {
            Work::Novel => Request::get("/v1/trending-tags/novel", &[FILTER]),
            Work::Illust | Work::Manga => Request::get("/v1/trending-tags/illust", &[FILTER]),
        }
    }

    #[must_use]
    pub fn illust(id: IllustId) -> Request {
        Request::get(
            "/v1/illust/detail",
            &[FILTER, ("illust_id", &id.to_string())],
        )
    }

    #[must_use]
    pub fn related(id: IllustId) -> Request {
        Request::get(
            "/v2/illust/related",
            &[FILTER, ("illust_id", &id.to_string())],
        )
    }

    #[must_use]
    pub fn ugoira(id: IllustId) -> Request {
        Request::get("/v1/ugoira/metadata", &[("illust_id", &id.to_string())])
    }

    #[must_use]
    pub fn illust_series(id: SeriesId) -> Request {
        Request::get(
            "/v1/illust/series",
            &[FILTER, ("illust_series_id", &id.to_string())],
        )
    }

    #[must_use]
    pub fn novel(id: NovelId) -> Request {
        Request::get("/v2/novel/detail", &[("novel_id", &id.to_string())])
    }

    #[must_use]
    pub fn novel_text(id: NovelId) -> Request {
        Request::get(
            "/webview/v2/novel",
            &[("id", &id.to_string()), ("viewer_version", NOVEL_VIEWER)],
        )
    }

    #[must_use]
    pub fn novel_series(id: SeriesId) -> Request {
        Request::get("/v2/novel/series", &[("series_id", &id.to_string())])
    }

    #[must_use]
    pub fn user(id: UserId) -> Request {
        Request::get("/v1/user/detail", &[FILTER, ("user_id", &id.to_string())])
    }

    #[must_use]
    pub fn user_works(id: UserId, work: Work) -> Request {
        let user = id.to_string();
        match work {
            Work::Illust => Request::get(
                "/v1/user/illusts",
                &[FILTER, ("user_id", &user), ("type", "illust")],
            ),
            Work::Manga => Request::get(
                "/v1/user/illusts",
                &[FILTER, ("user_id", &user), ("type", "manga")],
            ),
            Work::Novel => Request::get("/v1/user/novels", &[FILTER, ("user_id", &user)]),
        }
    }

    #[must_use]
    pub fn bookmarks(
        user: UserId,
        work: Work,
        visibility: Visibility,
        tag: Option<&str>,
    ) -> Request {
        let user = user.to_string();
        let mut query = vec![
            FILTER,
            ("user_id", user.as_str()),
            ("restrict", visibility.code()),
        ];
        if let Some(tag) = tag {
            query.push(("tag", tag));
        }
        let path = match work {
            Work::Novel => "/v1/user/bookmarks/novel",
            Work::Illust | Work::Manga => "/v1/user/bookmarks/illust",
        };
        Request::get(path, &query)
    }

    #[must_use]
    pub fn bookmark_tags(user: UserId, work: Work, visibility: Visibility) -> Request {
        let path = match work {
            Work::Novel => "/v1/user/bookmark-tags/novel",
            Work::Illust | Work::Manga => "/v1/user/bookmark-tags/illust",
        };
        Request::get(
            path,
            &[
                ("user_id", &user.to_string()),
                ("restrict", visibility.code()),
            ],
        )
    }

    #[must_use]
    pub fn followed_users(user: UserId, visibility: Visibility) -> Request {
        Request::get(
            "/v1/user/following",
            &[
                FILTER,
                ("user_id", &user.to_string()),
                ("restrict", visibility.code()),
            ],
        )
    }

    #[must_use]
    pub fn followers(user: UserId) -> Request {
        Request::get(
            "/v1/user/follower",
            &[FILTER, ("user_id", &user.to_string())],
        )
    }

    #[must_use]
    pub fn related_users(user: UserId) -> Request {
        Request::get(
            "/v1/user/related",
            &[FILTER, ("seed_user_id", &user.to_string())],
        )
    }

    #[must_use]
    pub fn recommended_users() -> Request {
        Request::get("/v1/user/recommended", &[FILTER])
    }

    #[must_use]
    pub fn follow(user: UserId, visibility: Visibility) -> Request {
        Request::post(
            "/v1/user/follow/add",
            &[
                ("user_id", &user.to_string()),
                ("restrict", visibility.code()),
            ],
        )
    }

    #[must_use]
    pub fn unfollow(user: UserId) -> Request {
        Request::post("/v1/user/follow/delete", &[("user_id", &user.to_string())])
    }

    #[must_use]
    pub fn bookmark(subject: Subject, visibility: Visibility, tags: &[String]) -> Request {
        let (path, field, id) = match subject {
            Subject::Illust(id) => ("/v2/illust/bookmark/add", "illust_id", id.to_string()),
            Subject::Novel(id) => ("/v2/novel/bookmark/add", "novel_id", id.to_string()),
        };
        let mut form = vec![(field, id.as_str()), ("restrict", visibility.code())];
        form.extend(tags.iter().map(|tag| ("tags[]", tag.as_str())));
        Request::post(path, &form)
    }

    #[must_use]
    pub fn unbookmark(subject: Subject) -> Request {
        match subject {
            Subject::Illust(id) => Request::post(
                "/v1/illust/bookmark/delete",
                &[("illust_id", &id.to_string())],
            ),
            Subject::Novel(id) => Request::post(
                "/v1/novel/bookmark/delete",
                &[("novel_id", &id.to_string())],
            ),
        }
    }

    #[must_use]
    pub fn bookmark_detail(subject: Subject) -> Request {
        match subject {
            Subject::Illust(id) => Request::get(
                "/v2/illust/bookmark/detail",
                &[("illust_id", &id.to_string())],
            ),
            Subject::Novel(id) => Request::get(
                "/v2/novel/bookmark/detail",
                &[("novel_id", &id.to_string())],
            ),
        }
    }

    #[must_use]
    pub fn comments(subject: Subject) -> Request {
        match subject {
            Subject::Illust(id) => {
                Request::get("/v3/illust/comments", &[("illust_id", &id.to_string())])
            }
            Subject::Novel(id) => {
                Request::get("/v3/novel/comments", &[("novel_id", &id.to_string())])
            }
        }
    }

    #[must_use]
    pub fn replies(subject: Subject, comment: CommentId) -> Request {
        let path = match subject {
            Subject::Illust(_) => "/v2/illust/comment/replies",
            Subject::Novel(_) => "/v2/novel/comment/replies",
        };
        Request::get(path, &[("comment_id", &comment.to_string())])
    }

    #[must_use]
    pub fn comment(subject: Subject, speech: &Speech, parent: Option<CommentId>) -> Request {
        let (path, field, id) = match subject {
            Subject::Illust(id) => ("/v1/illust/comment/add", "illust_id", id.to_string()),
            Subject::Novel(id) => ("/v1/novel/comment/add", "novel_id", id.to_string()),
        };
        let stamp;
        let parent = parent.map(|parent| parent.to_string());
        let mut form = vec![(field, id.as_str())];
        match speech {
            Speech::Text(text) => form.push(("comment", text.as_str())),
            Speech::Stamp(id) => {
                stamp = id.to_string();
                form.push(("stamp_id", stamp.as_str()));
            }
        }
        if let Some(parent) = &parent {
            form.push(("parent_comment_id", parent));
        }
        Request::post(path, &form)
    }

    #[must_use]
    pub fn delete_comment(subject: Subject, comment: CommentId) -> Request {
        let path = match subject {
            Subject::Illust(_) => "/v1/illust/comment/delete",
            Subject::Novel(_) => "/v1/novel/comment/delete",
        };
        Request::post(path, &[("comment_id", &comment.to_string())])
    }

    #[must_use]
    pub fn stamps() -> Request {
        Request::get("/v1/stamps", &[])
    }

    #[must_use]
    pub fn notifications() -> Request {
        Request::get("/v1/notification/list", &[])
    }

    #[must_use]
    pub fn notification_group(id: NotificationId) -> Request {
        Request::get(
            "/v1/notification/view-more",
            &[("notification_id", &id.to_string())],
        )
    }

    #[must_use]
    pub fn set_marker(novel: NovelId, page: u32) -> Request {
        Request::post(
            "/v1/novel/marker/add",
            &[
                ("novel_id", &novel.to_string()),
                ("page", &page.to_string()),
            ],
        )
    }
}
