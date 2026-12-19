use jiff::civil::date;
use jiff::tz::TimeZone;
use pixiv_api::oauth::{self, ClientHash};
use pixiv_api::{
    Chart, IllustId, Method, NovelId, Request, Search, Sort, Span, Speech, Subject, UserId,
    Visibility, Work,
};

#[test]
fn client_hash_signs_the_local_time() {
    let now = date(2026, 12, 16)
        .at(14, 30, 0, 0)
        .to_zoned_datetime(TimeZone::fixed(jiff::tz::offset(9)))
        .expect("the time exists");
    let signed = ClientHash::at(&now);
    assert_eq!(signed.time, "2026-12-16T14:30:00+09:00");
    assert_eq!(signed.hash, "c34c02feb57848b28dab4dacb709011c");
}

#[test]
fn sign_in_reads_the_code_from_the_app_callback() {
    let login = oauth::login_url("challenge-value");
    assert!(login.starts_with("https://app-api.pixiv.net/web/v1/login?"));
    assert!(login.contains("code_challenge=challenge-value"));
    assert!(login.contains("code_challenge_method=S256"));
    assert!(login.contains("client=pixiv-android"));
    assert_eq!(
        oauth::callback_code(
            "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?state=s&code=abc123"
        ),
        None,
        "the web callback's code belongs to pixiv's own exchange"
    );
    assert_eq!(
        oauth::callback_code("pixiv://account/login?code=xyz&via=login"),
        Some("xyz".to_owned())
    );
    assert_eq!(
        oauth::callback_code("https://accounts.pixiv.net/login?code=no"),
        None
    );
}

#[test]
fn requests_name_the_documented_endpoints() {
    let cases = [
        (
            Request::ranking(Work::Manga, Chart::Weekly, Some(date(2026, 12, 1))),
            "https://app-api.pixiv.net/v1/illust/ranking?filter=for_ios&mode=week_manga&date=2026-12-01",
        ),
        (
            Request::following(Work::Novel, Some(Visibility::Private)),
            "https://app-api.pixiv.net/v1/novel/follow?restrict=private",
        ),
        (
            Request::user_works(UserId::new(7), Work::Manga),
            "https://app-api.pixiv.net/v1/user/illusts?filter=for_ios&user_id=7&type=manga",
        ),
        (
            Request::bookmarks(UserId::new(7), Work::Novel, Visibility::Public, Some("星")),
            "https://app-api.pixiv.net/v1/user/bookmarks/novel?filter=for_ios&user_id=7&restrict=public&tag=%E6%98%9F",
        ),
        (
            Request::novel_text(NovelId::new(4001)),
            "https://app-api.pixiv.net/webview/v2/novel?id=4001&viewer_version=20221031_ai",
        ),
    ];
    for (request, url) in cases {
        assert_eq!(request.method, Method::Get);
        assert_eq!(request.url, url);
    }
    let mut search = Search::new("夏 空", Work::Illust);
    search.sort = Sort::Popular;
    search.span = Span::Week;
    search.hide_ai = true;
    let searched = Request::search(&search).url;
    assert!(searched.starts_with("https://app-api.pixiv.net/v1/search/illust?"));
    for part in [
        "word=%E5%A4%8F+%E7%A9%BA",
        "search_target=partial_match_for_tags",
        "sort=popular_desc",
        "duration=within_last_week",
        "search_ai_type=1",
    ] {
        assert!(searched.contains(part), "{searched} lacks {part}");
    }
}

#[test]
fn actions_post_their_forms() {
    let bookmark = Request::bookmark(
        Subject::Illust(IllustId::new(5)),
        Visibility::Private,
        &["a".to_owned(), "b".to_owned()],
    );
    assert_eq!(bookmark.method, Method::Post);
    assert_eq!(
        bookmark.url,
        "https://app-api.pixiv.net/v2/illust/bookmark/add"
    );
    assert_eq!(
        bookmark.form,
        [
            ("illust_id".to_owned(), "5".to_owned()),
            ("restrict".to_owned(), "private".to_owned()),
            ("tags[]".to_owned(), "a".to_owned()),
            ("tags[]".to_owned(), "b".to_owned()),
        ]
    );
    let reply = Request::comment(
        Subject::Novel(NovelId::new(6)),
        &Speech::Stamp(301),
        Some(pixiv_api::CommentId::new(9)),
    );
    assert_eq!(reply.url, "https://app-api.pixiv.net/v1/novel/comment/add");
    assert_eq!(
        reply.form,
        [
            ("novel_id".to_owned(), "6".to_owned()),
            ("stamp_id".to_owned(), "301".to_owned()),
            ("parent_comment_id".to_owned(), "9".to_owned()),
        ]
    );
}
