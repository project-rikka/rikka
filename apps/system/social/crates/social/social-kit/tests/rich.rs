use social_kit::{Mark, Marked, Rich};

#[test]
fn html_keeps_breaks_bold_and_links() {
    let rich = Rich::from_html(
        "Hello <strong>world</strong><br />see <a href=\"https://example.com/a?b=1&amp;c=2\">here</a>&nbsp;!<br><br>",
    );
    assert_eq!(rich.text(), "Hello world\nsee here\u{a0}!");
    assert_eq!(
        rich.marks(),
        [
            Marked {
                range: 6..11,
                mark: Mark::Bold,
            },
            Marked {
                range: 16..20,
                mark: Mark::Link("https://example.com/a?b=1&c=2".to_owned()),
            },
        ]
    );
}

#[test]
fn bare_urls_become_links() {
    let rich = Rich::linked(
        "作品はこちら https://www.pixiv.net/artworks/1。 and (http://a.example/b?c=d). https:// alone",
    );
    assert_eq!(
        rich.links().map(|(_, url)| url).collect::<Vec<_>>(),
        ["https://www.pixiv.net/artworks/1", "http://a.example/b?c=d"]
    );
}

#[test]
fn utf16_offsets_land_on_characters() {
    let mut rich = Rich::plain("絵🎨を見る");
    rich.mark_utf16(1, 2, Mark::Bold);
    rich.mark_utf16(3, 1, Mark::Link("https://example.com".to_owned()));
    rich.mark_utf16(2, 1, Mark::Bold);
    assert_eq!(
        rich.marks()
            .iter()
            .map(|marked| &rich.text()[marked.range.clone()])
            .collect::<Vec<_>>(),
        ["🎨", "を"]
    );
}
