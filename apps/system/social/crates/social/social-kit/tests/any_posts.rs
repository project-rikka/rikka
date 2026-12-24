use rikka_test_property::check;
use social_kit::{Mark, Rich};

const PIECES: [&str; 16] = [
    "<b>",
    "</b>",
    "<strong>",
    "<a href=\"https://a.b\">",
    "<a href=",
    "</a>",
    "<br>",
    "<p>",
    "&amp;",
    "&#",
    "https://",
    "http://例え.jp/絵?q=1",
    "。",
    "🎨",
    "\u{a0}",
    " ",
];

fn assert_marks_fit(rich: &Rich) {
    for marked in rich.marks() {
        assert!(!marked.range.is_empty(), "{rich:?}");
        assert!(rich.text().get(marked.range.clone()).is_some(), "{rich:?}");
    }
}

#[test]
fn any_post_is_marked_within_its_text() {
    check(
        |source| {
            let marks = source.vec(0..=4, |source| (source.below(20), source.below(20)));
            (source.text_of(&PIECES, 0..=12), marks)
        },
        |(text, marks)| {
            assert_marks_fit(&Rich::from_html(&text));
            let mut rich = Rich::linked(&text);
            assert_eq!(rich.text(), text);
            for (offset, length) in marks {
                rich.mark_utf16(offset, length, Mark::Bold);
                rich.mark(offset..offset + length, Mark::Bold);
            }
            assert_marks_fit(&rich);
        },
    );
}
