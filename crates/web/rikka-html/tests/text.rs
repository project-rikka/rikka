use rikka_html::decode;

#[test]
fn character_references_decode() {
    let cases = [
        ("plain", "plain"),
        (
            "&lt;a&gt; &amp; &quot;b&quot; &apos;c&#39;",
            "<a> & \"b\" 'c'",
        ),
        (
            "&nbsp;&copy;&eacute;&Omega;&omega;&hellip;&rarr;",
            "\u{a0}©éΩω…→",
        ),
        ("&#x41;&#66;&#X43", "ABC"),
        ("&#150;&#0;&#xD800;&#x110000;", "–\u{fffd}\u{fffd}\u{fffd}"),
        ("&unknown; &amp &; &#; a&b=c", "&unknown; &amp &; &#; a&b=c"),
    ];
    for (encoded, expected) in cases {
        assert_eq!(decode(encoded), expected, "{encoded}");
    }
}
