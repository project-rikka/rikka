use rikka_html::{Document, Selector};

const PAGE: &str = "\
<div id=main class=\"results wide\">\
  <div class=\"result first\" data-url=\"https://one.example/\"><h2><a href=/one>One</a></h2>\
    <p class=snippet>about <b>one</b></p></div>\
  <div class=\"result ad\"><h2><a>Ad</a></h2></div>\
  <section><div class=result><h2><a href=/two title=Second>Two</a></h2>\
    <span class=\"meta date\">today</span></div></section>\
  <form action=/search><input type=submit value=Next><input name=q value=rust>\
    <input type=hidden name=page value=2></form>\
</div>";

fn selected(selector: &str) -> Vec<String> {
    let document = Document::parse(PAGE);
    let selector = Selector::parse(selector).expect("selector parses");
    document
        .select(&selector)
        .map(|element| {
            let text = element.text().collect::<String>();
            match text.trim().is_empty() {
                true => element.attribute("name").unwrap_or_default().into_owned(),
                false => text.trim().to_owned(),
            }
        })
        .collect()
}

#[test]
fn selectors_pick_elements_in_document_order() {
    let cases = [
        ("h2 a", vec!["One", "Ad", "Two"]),
        ("H2 > A[HREF]", vec!["One", "Two"]),
        ("#main > div.result:not(.ad) a", vec!["One"]),
        ("div.result.first a, section a", vec!["One", "Two"]),
        ("[data-url] b", vec!["one"]),
        ("a[title='Second']", vec!["Two"]),
        ("[class*='et'] b, span.meta.date", vec!["one", "today"]),
        ("input[name]:not([type='submit'])", vec!["q", "page"]),
        (
            "form[action=\"/search\"] > input[type=hidden]",
            vec!["page"],
        ),
        ("* > section > div", vec!["Twotoday"]),
        ("div.result > a", vec![]),
        ("#main div.results", vec![]),
    ];
    for (selector, expected) in cases {
        assert_eq!(selected(selector), expected, "{selector}");
    }
}

#[test]
fn malformed_selectors_are_refused() {
    for selector in [
        "",
        "div >",
        "a,",
        ".",
        "[href",
        "a:hover",
        "a[b^='c']",
        "a ! b",
    ] {
        assert!(Selector::parse(selector).is_err(), "{selector}");
    }
}
