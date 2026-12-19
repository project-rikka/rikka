use bilibili_api::{
    Bvid, CommentPage, Cursor, DynamicBody, Entry, Error, Mid, Source, Thread, envelope,
};
use serde_json::json;
use social_kit::Mark;

fn links(rich: &social_kit::Rich) -> Vec<(String, String)> {
    rich.marks()
        .iter()
        .filter_map(|marked| match &marked.mark {
            Mark::Link(url) => Some((rich.text()[marked.range.clone()].to_owned(), url.clone())),
            Mark::Bold => None,
        })
        .collect()
}

#[test]
fn envelope_maps_codes_to_errors() {
    assert_eq!(
        envelope(&json!({ "code": -101, "message": "账号未登录" })),
        Err(Error::SignedOut)
    );
    assert_eq!(
        envelope(&json!({ "code": -352, "message": "风控校验失败" })),
        Err(Error::Risk(-352))
    );
    assert!(matches!(
        envelope(&json!({ "code": -404, "message": "啥都木有" })),
        Err(Error::Missing(_))
    ));
    assert_eq!(
        envelope(&json!({ "code": 0, "result": { "a": 1 } })),
        Ok(&json!({ "a": 1 }))
    );
}

#[test]
fn comment_pages_pin_once_and_mark_mentions() {
    let body = super::data("comments.json");
    let page = CommentPage::from_json(envelope(&body).expect("success"), true);
    let ids: Vec<u64> = page
        .comments
        .iter()
        .map(|comment| comment.rpid.get())
        .collect();
    assert_eq!(ids, vec![1001, 1002]);
    assert!(page.comments[0].pinned);
    assert_eq!(page.count, 1290);
    assert_eq!(
        page.next.as_deref(),
        Some(r#"{"type":1,"direction":1,"data":{"pn":2}}"#)
    );
    let reply = &page.comments[1];
    assert!(reply.liked && reply.up_liked);
    assert_eq!(reply.location.as_deref(), Some("IP属地：上海"));
    assert_eq!(reply.replies.len(), 1);
    assert_eq!(
        reply.thread,
        Thread {
            kind: 1,
            oid: 170_001
        }
    );
    assert_eq!(
        links(&reply.content.rich),
        vec![
            ("@bob".to_owned(), "https://space.bilibili.com/8".to_owned()),
            (
                "原神".to_owned(),
                "https://search.bilibili.com/all?keyword=%E5%8E%9F%E7%A5%9E".to_owned()
            ),
        ]
    );
    assert_eq!(
        reply.content.emotes[0].url,
        "https://i0.hdslb.com/bfs/emote/doge.png"
    );
}

#[test]
fn dynamics_parse_forwards_and_pictures() {
    let body = super::data("dynamics.json");
    let listing = Source::Dynamics
        .parse(envelope(&body).expect("success"), None)
        .expect("the page parses");
    assert_eq!(
        listing.next,
        Some(Cursor::Offset("915341342331797504".to_owned()))
    );
    let [Entry::Dynamic(forward), Entry::Dynamic(drawing)] = listing.entries.as_slice() else {
        panic!("two dynamics");
    };
    assert!(forward.liked);
    assert_eq!(forward.stat.likes, 9);
    assert_eq!(
        forward.thread,
        Some(Thread {
            kind: 17,
            oid: 915_341_342_331_797_505
        })
    );
    assert_eq!(
        links(&forward.text),
        vec![("@bob".to_owned(), "https://space.bilibili.com/8".to_owned())]
    );
    let original = forward.forwarded.as_ref().expect("the forwarded dynamic");
    assert_eq!(original.author.mid, Mid::new(2));
    let DynamicBody::Video(video) = &original.body else {
        panic!("a video body");
    };
    assert_eq!(video.bvid, Bvid::parse("BV17x411w7KC").expect("valid"));
    assert_eq!(video.duration.as_secs(), 215);
    assert_eq!(video.stat.danmaku, 33);
    assert_eq!(drawing.text.text(), "pictures");
    let DynamicBody::Pictures(pictures) = &drawing.body else {
        panic!("a picture body");
    };
    assert_eq!(pictures[0].url, "https://i0.hdslb.com/bfs/new_dyn/p.jpg");
}
