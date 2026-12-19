use pixiv_api::{
    Address, AiType, Cursor, Error, IllustId, IllustKind, Rating, SeriesId, UserId, parse,
};
use serde_json::{Value, json};
use social_kit::Mark;

fn illusts() -> Value {
    serde_json::from_str(&crate::data("illusts.json")).expect("the sample is JSON")
}

#[test]
fn illust_lists_keep_readable_visible_works() {
    let page = parse::illusts(&illusts());
    assert_eq!(
        page.items
            .iter()
            .map(|illust| illust.id)
            .collect::<Vec<_>>(),
        [IllustId::new(101), IllustId::new(102)]
    );
    assert_eq!(
        page.next,
        Some(Cursor(
            "https://app-api.pixiv.net/v1/illust/recommended?offset=30".to_owned()
        ))
    );
}

#[test]
fn single_and_multi_page_works_list_every_page() {
    let page = parse::illusts(&illusts());
    let single = &page.items[0];
    assert_eq!(single.kind, IllustKind::Illust);
    assert_eq!(single.pages.len(), 1);
    assert_eq!(
        single.pages[0].best(),
        Some("https://i.pximg.net/img-original/img/2026/07/01/00/00/00/101_p0.png")
    );
    assert_eq!(single.user.id, UserId::new(7));
    assert!(single.user.followed);
    assert_eq!(single.tags[0].translated.as_deref(), Some("original"));
    assert_eq!(single.tags[1].translated, None);
    assert_eq!(single.ai, AiType::Human);
    assert_eq!(single.created.as_second(), 1_782_831_600);
    let multi = &page.items[1];
    assert_eq!(multi.kind, IllustKind::Manga);
    assert_eq!(multi.rating, Rating::R18);
    assert_eq!(multi.ai, AiType::Generated);
    assert_eq!(
        multi.series.as_ref().map(|series| series.id),
        Some(SeriesId::new(55))
    );
    assert_eq!(
        multi
            .pages
            .iter()
            .filter_map(|page| page.best())
            .collect::<Vec<_>>(),
        ["https://i.pximg.net/p0.jpg", "https://i.pximg.net/p1.jpg"]
    );
}

#[test]
fn captions_become_rich_text() {
    let page = parse::illusts(&illusts());
    let caption = &page.items[0].caption;
    assert_eq!(caption.text(), "夏の空です\n続きは illust/102");
    assert!(
        caption
            .marks()
            .iter()
            .any(|marked| marked.mark == Mark::Bold)
    );
    let links: Vec<&str> = caption.links().map(|(_, url)| url).collect();
    assert_eq!(links, ["pixiv://illusts/102"]);
    assert_eq!(
        Address::parse(links[0]),
        Some(Address::Illust(IllustId::new(102)))
    );
}

#[test]
fn bookmarking_counts_once() {
    let page = parse::illusts(&illusts());
    let illust = &page.items[0];
    let marked = illust.with_bookmark(true);
    assert!(marked.bookmarked);
    assert_eq!(marked.bookmarks, illust.bookmarks + 1);
    assert_eq!(marked.with_bookmark(true).bookmarks, marked.bookmarks);
    assert_eq!(marked.with_bookmark(false).bookmarks, illust.bookmarks);
}

#[test]
fn sign_in_answers_name_the_account() {
    let token = json!({
        "access_token": "a",
        "refresh_token": "r",
        "expires_in": 3600,
        "user": {
            "profile_image_urls": {"px_16x16": "s", "px_50x50": "m", "px_170x170": "l"},
            "id": "4242",
            "name": "Name",
            "account": "handle",
            "is_premium": true,
            "x_restrict": 2
        }
    });
    let me = parse::me(&token).expect("the answer names the account");
    assert_eq!(me.id, UserId::new(4242));
    assert_eq!(me.account, "handle");
    assert_eq!(me.avatar.as_deref(), Some("l"));
    assert!(me.premium);
    assert_eq!(me.allowed, Rating::R18G);
}

#[test]
fn failures_are_classified() {
    let oauth = r#"{"error":{"user_message":"","message":"Error occurred at the OAuth process. Please check your Access Token to fix this. Error Message: invalid_grant","reason":""}}"#;
    assert!(parse::is_token_rejected(400, oauth));
    assert!(matches!(parse::failure(400, oauth), Error::SignedOut(_)));
    assert!(matches!(
        parse::failure(403, r#"{"error":{"message":"Rate Limit"}}"#),
        Error::Throttled(_)
    ));
    assert!(matches!(parse::failure(404, "{}"), Error::Missing(_)));
    let grant = json!({
        "has_error": true,
        "errors": {"system": {"message": "The authorization code has expired", "code": 1508}},
        "error": "invalid_grant"
    });
    assert_eq!(
        parse::oauth_reason(&grant),
        Some("The authorization code has expired")
    );
    assert_eq!(
        parse::failure(400, r#"{"error":{"user_message":"Comment too long"}}"#),
        Error::Refused {
            status: 400,
            message: "Comment too long".to_owned()
        }
    );
}

#[test]
fn notifications_point_at_works() {
    let answer = json!({
        "notifications": [{
            "id": 9,
            "created_datetime": "2026-07-01T10:00:00+09:00",
            "type": 7,
            "content": {"text": "<b>someone</b> bookmarked your work", "left_image": "https://i.pximg.net/face.jpg", "right_image": "https://i.pximg.net/work.jpg"},
            "view_more": {"unread_exists": true, "title": "3 more"},
            "target_url": "pixiv://illusts/101",
            "is_read": true
        }],
        "next_url": null
    });
    let page = parse::notifications(&answer);
    let notification = &page.items[0];
    assert_eq!(notification.text.text(), "someone bookmarked your work");
    assert_eq!(
        notification.target,
        Some(Address::Illust(IllustId::new(101)))
    );
    assert_eq!(notification.group.as_deref(), Some("3 more"));
    assert!(notification.unread);
    assert_eq!(page.next, None);
}

#[test]
fn ugoira_metadata_offers_large_frames() {
    let answer = json!({
        "ugoira_metadata": {
            "zip_urls": {"medium": "https://i.pximg.net/img-zip-ugoira/img/2026/01/01/00/00/00/5_ugoira600x600.zip"},
            "frames": [{"file": "000000.jpg", "delay": 80}, {"file": "000001.jpg", "delay": 120}]
        }
    });
    let ugoira = parse::ugoira(&answer).expect("the animation is readable");
    assert_eq!(
        ugoira.zip_url(pixiv_api::UgoiraQuality::Large),
        "https://i.pximg.net/img-zip-ugoira/img/2026/01/01/00/00/00/5_ugoira1920x1080.zip"
    );
    assert_eq!(ugoira.duration().as_millis(), 200);
    assert!(parse::ugoira(&json!({"ugoira_metadata": {"frames": []}})).is_err());
}
