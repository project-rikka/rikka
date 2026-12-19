use pixiv_api::{Block, IllustId, Inline, NovelId, NovelText, Picture, SeriesId};

#[test]
fn novel_pages_keep_markup() {
    let novel = NovelText::from_html(&crate::data("novel.html")).expect("the page is readable");
    assert_eq!(novel.id, NovelId::new(4001));
    assert_eq!(novel.title, "星の話");
    assert_eq!(
        novel.series.as_ref().map(|series| series.id),
        Some(SeriesId::new(77))
    );
    assert_eq!(
        novel.previous.as_ref().map(|previous| previous.id),
        Some(NovelId::new(4000))
    );
    assert_eq!(novel.next, None);
    assert_eq!(novel.marker, Some(2));
    assert_eq!(novel.pages.len(), 2);
    assert_eq!(
        novel.pages[0].blocks,
        [
            Block::Chapter("はじまり".to_owned()),
            Block::Line(vec![
                Inline::Ruby {
                    base: "星空".to_owned(),
                    reading: "ほしぞら".to_owned(),
                },
                Inline::Text("を見上げた。".to_owned()),
            ]),
            Block::Blank,
            Block::Line(vec![
                Inline::Text("詳しくは".to_owned()),
                Inline::Link {
                    text: "こちら".to_owned(),
                    url: "https://example.com/stars".to_owned(),
                },
                Inline::Text("。".to_owned()),
            ]),
            Block::Picture(Picture::Artwork {
                illust: IllustId::new(101),
                page: 1,
                url: Some("https://i.pximg.net/101_m.jpg".to_owned()),
            }),
        ]
    );
    assert_eq!(
        novel.pages[1].blocks,
        [
            Block::Picture(Picture::Uploaded {
                id: 9,
                url: Some("https://i.pximg.net/9_1200.jpg".to_owned()),
            }),
            Block::Line(vec![
                Inline::Text("分岐はこちら".to_owned()),
                Inline::Jump(1)
            ]),
        ]
    );
    assert_eq!(novel.page_of_chapters(), [(0, "はじまり".to_owned())]);
    let plain = novel.plain_text();
    assert!(plain.starts_with("【はじまり】\n星空《ほしぞら》を見上げた。\n\n詳しくはこちら (https://example.com/stars)。\n"));
    assert!(plain.ends_with("分岐はこちら\n"));
}

#[test]
fn pages_without_data_are_refused() {
    assert!(NovelText::from_html("<html><body>maintenance</body></html>").is_err());
}
