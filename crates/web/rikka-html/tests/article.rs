use rikka_html::Article;
use url::Url;

const ADDRESS: &str = "https://example.com/docs/guide?page=2";

fn read(html: &str) -> Article {
    Article::read(html, &Url::parse(ADDRESS).expect("address parses"))
}

fn body(html: &str) -> String {
    read(&format!("<body><main><h1>Guide</h1>{html}</main></body>"))
        .into_markdown()
        .trim_start_matches("# Guide")
        .trim_start()
        .to_owned()
}

fn prose(about: &str) -> String {
    format!(
        "<p>{}</p>",
        format!("A sentence about {about}. ").repeat(20)
    )
}

#[test]
fn page_is_read_without_its_surroundings() {
    let story = prose("borrowing");
    let page = format!(
        "<html><head><title>Borrowing | Site</title>\
         <meta property=\"og:title\" content=\"Borrowing\">\
         <meta property=\"article:published_time\" content=\"2026-12-01\"></head>\
         <body class=\"has-sidebar\">\
         <div class=\"skip-link\"><a href=\"#main\">Skip to content</a></div>\
         <header><a href=\"/\">Home</a><button>Search</button></header>\
         <nav><ul><li><a href=\"/a\">Chapter one</a></li></ul></nav>\
         <div id=\"cookieBanner\">We value your privacy</div>\
         <article>\
         <div class=\"share-buttons\">Tweet this</div>\
         <ul class=\"toc\"><li><a href=\"#a\">Alpha</a><li><a href=\"#b\">Beta</a><li><a href=\"#c\">Gamma</a></ul>\
         <h2 id=\"a\">Alpha<a class=\"headerlink\" href=\"#a\">¶</a></h2>{story}\
         <h3>Leftover</h3><h2>Beta</h2>{story}{story}\
         <h2>Gamma</h2><p>The end.</p>\
         <p hidden>Secret</p>\
         </article>\
         <aside><h2>Related</h2><a href=\"/x\">Something else entirely</a></aside>\
         <div role=\"dialog\">Subscribe to our newsletter</div>\
         <footer>© Site</footer></body></html>"
    );
    let article = read(&page);
    let sentences = "A sentence about borrowing. ".repeat(20);
    let sentences = sentences.trim();
    assert_eq!(
        article.markdown(),
        format!(
            "# Borrowing\n\n## Alpha\n\n{sentences}\n\n## Beta\n\n{sentences}\n\n## Gamma\n\nThe end."
        )
    );
    assert_eq!(article.title(), Some("Borrowing"));
    assert_eq!(article.published(), Some("2026-12-01"));
    assert!(!article.is_sparse());
}

#[test]
fn text_is_never_lost_to_a_misleading_label() {
    let long = prose("ownership");
    let cases = [
        format!("<body><div class=\"page-sidebar\"><p>Intro</p>{long}</div></body>"),
        format!("<body><nav>{long}</nav><p>x</p></body>"),
        format!("<body><main><p>Loading</p></main><div class=\"post\">{long}</div></body>"),
        format!("<body><div class=\"share\"><h1>Title</h1></div>{long}</body>"),
        format!("<body><div class=\"lg:pl-sidebar no-footer\">{long}</div></body>"),
        "<body><div class=\"social\">Only this short note is here.</div></body>".to_owned(),
    ];
    for page in cases {
        let article = read(&page);
        let expected = match page.contains("ownership") {
            true => "A sentence about ownership.",
            false => "Only this short note",
        };
        assert!(article.markdown().contains(expected), "{page}");
    }
    assert!(
        read("<body><div class=\"share\"><h1>Title</h1></div><p>x</p></body>")
            .markdown()
            .contains("Title")
    );
}

#[test]
fn links_are_resolved_shortened_and_untracked() {
    let long = format!("/report?body={}", "x".repeat(600));
    let cases = [
        ("<a href=\"../intro\">Intro</a>", "[Intro](/intro)"),
        ("<a href=\"/a/b.html#c\">B</a>", "[B](/a/b.html#c)"),
        (
            "<a href=\"https://rust-lang.org/?utm_source=x&id=3&fbclid=y\">Rust</a>",
            "[Rust](https://rust-lang.org/?id=3)",
        ),
        (
            "<a href=\"//cdn.example.org/x\">CDN</a>",
            "[CDN](https://cdn.example.org/x)",
        ),
        ("<a href=\"#part\">part</a>", "part"),
        ("<a href=\"javascript:go()\">go</a>", "go"),
        (&format!("<a href=\"{long}\">Report</a>"), "Report"),
        (
            "<a href=\"https://rust-lang.org/\">https://rust-lang.org/</a>",
            "https://rust-lang.org/",
        ),
        (
            "<a href=\"/one\">One</a><a href=\"/two\">Two</a>",
            "[One](/one) [Two](/two)",
        ),
        (
            "<a href=\"/card\"><img alt=\"A photo\" src=\"p.png\"><h3>Card</h3><p>Summary</p></a>",
            "### [Card](/card)\n\nSummary",
        ),
        ("<a href=\"/logo\"><img alt=\"Logo\"></a>", "[Logo](/logo)"),
        (
            "<h2>fn <a href=\"/f\">f</a>() -> <a href=\"/r\">R</a></h2><p>x</p>",
            "## fn f() -> R\n\nx",
        ),
    ];
    for (html, expected) in cases {
        assert_eq!(body(html), expected, "{html}");
    }
}

#[test]
fn content_keeps_its_meaning() {
    let cases = [
        (
            "<div class=\"highlight\"><pre><code class=\"language-rust\"><span class=\"lineno\">1</span>fn main() {}\n</code></pre><button>Copy</button></div>",
            "```rust\nfn main() {}\n```",
        ),
        (
            "<pre><div>one</div><div>two</div></pre>",
            "```\none\ntwo\n```",
        ),
        (
            "<p>Mass: <math alttext=\"{\\displaystyle E=mc^{2}}\"><mi>E</mi></math></p>",
            "Mass: $E=mc^{2}$",
        ),
        (
            "<p><math display=\"block\"><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">x_1</annotation></semantics></math></p>",
            "$$x_1$$",
        ),
        (
            "<p>10<sup>6</sup> H<sub>2</sub>O<sup>[4]</sup></p>",
            "10^6 H_2O",
        ),
        ("<p>snake_case * 2 [x]</p>", "snake_case * 2 [x]"),
        ("<p># not a heading</p>", "\\# not a heading"),
        ("<p>Again</p><p>Again</p><hr><p>Then</p>", "Again\n\nThen"),
        (
            "<ul><li>one<ul><li>deeper</li></ul></li><li>two</li></ul>",
            "- one\n  - deeper\n- two",
        ),
        (
            "<table><tr><th>A</th><th>B</th></tr><tr><td>1|2</td><td><a href=\"/x\">x</a></td></tr></table>",
            "| A | B |\n| --- | --- |\n| 1\\|2 | [x](/x) |",
        ),
        (
            "<p><img src=\"/plot.png\" alt=\"Latency over time\"><img src=\"/px.gif\" alt=\"\"></p>",
            "![Latency over time](/plot.png)",
        ),
        (
            "<h2><button>What is it?</button></h2><p>An answer.</p>",
            "## What is it?\n\nAn answer.",
        ),
    ];
    for (html, expected) in cases {
        assert_eq!(body(html), expected, "{html}");
    }
}

#[test]
fn page_drawn_by_scripts_is_sparse() {
    let article = read(
        "<title>App</title><body><noscript>Enable JavaScript</noscript><div id=root></div>\
         <script>const text = '<p>not text</p>'.repeat(100)</script></body>",
    );
    assert!(article.is_sparse());
    assert_eq!(article.markdown(), "");
    assert_eq!(article.title(), Some("App"));
}
