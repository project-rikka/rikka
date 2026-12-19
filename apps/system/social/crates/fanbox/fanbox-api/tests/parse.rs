use fanbox_api::{Address, Cursor, Error, Piece, PostId, parse};
use serde_json::json;
use social_kit::Mark;

fn listed_post() -> serde_json::Value {
    json!({
        "id": "100",
        "title": "Weekly sketch",
        "feeRequired": 500,
        "publishedDatetime": "2026-07-01T00:00:00+09:00",
        "tags": ["sketch"],
        "isLiked": false,
        "likeCount": 3,
        "commentCount": 1,
        "isRestricted": true,
        "user": {"userId": "11", "name": "Artist", "iconUrl": "https://pixiv.pximg.net/c/160x160_90_a2_g5/fanbox/public/images/user/11/icon.jpeg"},
        "creatorId": "artist",
        "hasAdultContent": false,
        "cover": {"type": "cover_image", "url": "https://pixiv.pximg.net/c/1200x630_90_a2_g5/fanbox/public/images/post/100/cover.jpeg"},
        "excerpt": ""
    })
}

#[test]
fn feeds_read_items_and_next_pages() {
    let answer = json!({"body": {"items": [listed_post(), {"title": "no id"}], "nextUrl": "https://api.fanbox.cc/post.listHome?limit=10&maxId=99"}});
    let page = parse::posts(&answer).expect("the feed is readable");
    assert_eq!(page.items.len(), 1);
    let post = &page.items[0];
    assert_eq!(post.id, PostId("100".to_owned()));
    assert_eq!(post.author.id, "11");
    assert!(post.restricted);
    assert_eq!(post.fee, 500);
    assert!(
        post.cover
            .as_deref()
            .is_some_and(|cover| cover.ends_with("cover.jpeg"))
    );
    assert_eq!(post.with_like().likes, 4);
    assert_eq!(
        page.next,
        Some(Cursor(vec![
            "https://api.fanbox.cc/post.listHome?limit=10&maxId=99".to_owned()
        ]))
    );
    let plain = json!({"body": [listed_post()]});
    assert_eq!(
        parse::posts(&plain)
            .expect("the list is readable")
            .items
            .len(),
        1
    );
}

#[test]
fn articles_resolve_blocks_and_maps() {
    let mut post = listed_post();
    post["isRestricted"] = json!(false);
    post["type"] = json!("article");
    post["nextPost"] = json!({"id": "101", "title": "Next"});
    post["prevPost"] = json!(null);
    post["body"] = json!({
        "blocks": [
            {"type": "header", "text": "Hello"},
            {"type": "p", "text": "絵🎨 link", "styles": [{"type": "bold", "offset": 0, "length": 1}], "links": [{"offset": 4, "length": 4, "url": "https://example.com"}]},
            {"type": "image", "imageId": "i1"},
            {"type": "file", "fileId": "f1"},
            {"type": "embed", "embedId": "e1"},
            {"type": "url_embed", "urlEmbedId": "u1"},
            {"type": "image", "imageId": "missing"}
        ],
        "imageMap": {"i1": {"id": "i1", "extension": "png", "width": 800, "height": 600, "originalUrl": "https://downloads.fanbox.cc/images/post/100/i1.png", "thumbnailUrl": "https://downloads.fanbox.cc/images/post/100/w/1200/i1.jpeg"}},
        "fileMap": {"f1": {"id": "f1", "name": "pack", "extension": "zip", "size": 2048, "url": "https://downloads.fanbox.cc/files/post/100/f1.zip"}},
        "embedMap": {"e1": {"id": "e1", "serviceProvider": "youtube", "contentId": "abc"}},
        "urlEmbedMap": {"u1": {"id": "u1", "type": "fanbox.post", "postInfo": {"id": "55", "title": "Old", "creatorId": "artist"}}}
    });
    let article =
        parse::article(&json!({"body": {"post": post}})).expect("the article is readable");
    assert_eq!(
        article.next.as_ref().map(|next| next.id.0.as_str()),
        Some("101")
    );
    assert_eq!(article.previous, None);
    assert_eq!(article.pieces.len(), 6);
    assert_eq!(article.pieces[0], Piece::Heading("Hello".to_owned()));
    let Piece::Paragraph(paragraph) = &article.pieces[1] else {
        panic!("the second block is a paragraph");
    };
    let marked: Vec<(&str, &Mark)> = paragraph
        .marks()
        .iter()
        .map(|marked| (&paragraph.text()[marked.range.clone()], &marked.mark))
        .collect();
    assert_eq!(
        marked,
        [
            ("絵", &Mark::Bold),
            ("link", &Mark::Link("https://example.com".to_owned()))
        ]
    );
    let Piece::File(file) = &article.pieces[3] else {
        panic!("the fourth block is a file");
    };
    assert_eq!(file.file_name(), "pack.zip");
    assert_eq!(
        article.pieces[4],
        Piece::Link {
            url: "https://www.youtube.com/watch?v=abc".to_owned(),
            title: None
        }
    );
    let Piece::Link { url, title } = &article.pieces[5] else {
        panic!("the last block links a post");
    };
    assert_eq!(
        Address::parse(url),
        Some(Address::Post {
            creator: Some("artist".to_owned()),
            id: PostId("55".to_owned())
        })
    );
    assert_eq!(title.as_deref(), Some("Old"));
}

#[test]
fn restricted_articles_have_no_pieces() {
    let mut post = listed_post();
    post["type"] = json!("image");
    post["body"] = json!(null);
    let article = parse::article(&json!({"body": post})).expect("the article is readable");
    assert!(article.pieces.is_empty());
    assert!(article.post.restricted);
}

#[test]
fn comment_threads_nest_replies() {
    let answer = json!({"body": {"commentList": {"items": [{
        "id": "c1", "body": "nice", "createdDatetime": "2026-07-01T00:00:00+09:00", "likeCount": 2, "isLiked": true, "isOwn": false,
        "user": {"userId": 5, "name": "Fan", "iconUrl": null},
        "replies": [{"id": "c2", "body": "thanks", "createdDatetime": "2026-07-01T01:00:00+09:00", "user": {"userId": "11", "name": "Artist"}, "isOwn": true}]
    }], "nextUrl": null}}});
    let page = parse::comments(&answer).expect("the comments are readable");
    assert_eq!(page.items[0].user.id, "5");
    assert_eq!(page.items[0].replies[0].body, "thanks");
    assert!(page.items[0].replies[0].own);
    assert_eq!(page.next, None);
}

#[test]
fn status_errors_are_classified() {
    assert_eq!(Error::from_status(401, "{}"), Error::SignedOut);
    assert_eq!(
        Error::from_status(403, "<html>ブロックされました</html>"),
        Error::Blocked
    );
    assert!(matches!(
        Error::from_status(400, r#"{"error":"general_error"}"#),
        Error::Refused { status: 400, .. }
    ));
}

#[test]
fn creator_pages_list_urls() {
    let answer = json!({"body": ["https://api.fanbox.cc/post.listCreator?creatorId=a&maxId=1", "https://api.fanbox.cc/post.listCreator?creatorId=a&maxId=2"]});
    let pages = parse::creator_pages(&answer).expect("the pages are readable");
    let cursor = Cursor(pages);
    let (first, rest) = cursor.split().expect("there is a first page");
    assert!(first.ends_with("maxId=1"));
    assert_eq!(
        rest.and_then(|rest| rest.split())
            .map(|(second, last)| (second.ends_with("maxId=2"), last)),
        Some((true, None))
    );
}
