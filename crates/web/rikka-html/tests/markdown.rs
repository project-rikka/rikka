use rikka_html::Document;

fn converted(html: &str) -> String {
    Document::parse(html).to_markdown()
}

#[test]
fn structure_converts() {
    let cases = [
        (
            "<h1>Title</h1><p>one <b>bold</b> and <i>slanted</i></p>",
            "# Title\n\none **bold** and *slanted*",
        ),
        (
            "<ul><li>one<li>two<ol start=\"3\"><li>three</ol></ul>",
            "- one\n\n- two\n\n  3. three",
        ),
        ("<ul><li>one</li> <li>two</li></ul>", "- one\n- two"),
        (
            "<blockquote><p>quoted</p><blockquote>deeper</blockquote></blockquote>",
            "> quoted\n>\n> > deeper",
        ),
        (
            "<pre>\nfn main() {\n    ```\n}</pre>",
            "````\nfn main() {\n    ```\n}\n````",
        ),
        ("<p>a<br><br><br><br>b</p>", "a\\\n\\\nb"),
        ("<p>a</p><hr><hr><p>b</p><hr>", "a\n\n***\n\nb"),
        (
            "<table><thead><tr><th>Item</th><th>Price</th></tr></thead>\
             <tr><td>Tea | green</td><td colspan=\"2\">¥300</td></tr></table>",
            "| Item | Price |  |\n| --- | --- | --- |\n| Tea \\| green | ¥300 |  |",
        ),
        (
            "<table><tr><th>A</th><th>B</th><th>C</th></tr>\
             <tr><td rowspan=\"2\">a</td><td>b1</td><td>c1</td></tr>\
             <tr><td>b2</td><td>c2</td></tr></table>",
            "| A | B | C |\n| --- | --- | --- |\n| a | b1 | c1 |\n|  | b2 | c2 |",
        ),
        (
            "<ul><li>a</ul><ul><li>b</ul><ul><li>c</ul><ol><li>d</ol><ol start=\"5\"><li>e</ol>",
            "- a\n\n* b\n\n- c\n\n1. d\n\n5) e",
        ),
        (
            "<p><span style=\"font-weight: 700\">heavy</span> <s>gone</s> <code>a`b</code></p>",
            "**heavy** ~~gone~~ ``a`b``",
        ),
        ("<p><b>bold </b>text</p>", "**bold** text"),
        ("<p>重要<b>「注意」</b>です</p>", "重要「注意」です"),
    ];
    for (html, expected) in cases {
        assert_eq!(converted(html), expected, "{html}");
    }
}

#[test]
fn links_keep_only_web_and_mail_targets() {
    let cases = [
        (
            "<a href=\" https://example.com/a b?x=<y> \">site</a>",
            "[site](<https://example.com/a%20b?x=%3Cy%3E>)",
        ),
        (
            "<a href=\"mailto:help@example.com\">mail us</a>",
            "[mail us](<mailto:help@example.com>)",
        ),
        ("<a href=\"javascript:alert(1)\">run</a>", "run"),
        ("<a href=\"/relative\">here</a>", "here"),
        (
            "<a href=\"https://example.com\"><div><b>Open</b></div></a>",
            "[**Open**](<https://example.com>)",
        ),
        (
            "<a href=\"https://example.com\"><img src=\"https://t.example/b.png\" alt=\"Track order\"></a>",
            "[Track order](<https://example.com>)",
        ),
        (
            "Wow!<a href=\"https://example.com\">site</a>",
            "Wow\\![site](<https://example.com>)",
        ),
        (
            "<table><tr><th>Link</th><th>N</th></tr>\
             <tr><td><a href=\"https://a.example/?u=a|b\">x</a></td><td>1</td></tr></table>",
            "| Link | N |\n| --- | --- |\n| [x](<https://a.example/?u=a%7Cb>) | 1 |",
        ),
    ];
    for (html, expected) in cases {
        assert_eq!(converted(html), expected, "{html}");
    }
}

#[test]
fn hidden_and_remote_content_is_dropped() {
    let html = "<html><head><title>t</title><style>p{color:red}</style></head><body>\
        <div style=\"display:none; max-height:0\">preheader&zwnj;&nbsp;&zwnj;</div>\
        <span hidden>secret</span><p style=\"visibility: hidden !important\">ghost</p>\
        <img src=\"https://tracker.example/pixel.gif\" alt=\"pixel\">\
        <script>alert(1)</script><p>body</p></body></html>";
    let deep = format!(
        "{}<style>p{{color:red}}</style><span hidden>secret</span>deep{}",
        "<span>".repeat(400),
        "</span>".repeat(400)
    );

    assert_eq!(converted(html), "body");
    assert_eq!(converted(&deep), "deep");
}
