use ade_chat::mentioned;

#[test]
fn sent_draft_lists_mentions_once() {
    for (draft, paths) in [
        (
            "compare @a/one.rs with @\"b/two three.rs\", and @a/one.rs again",
            vec!["a/one.rs", "b/two three.rs"],
        ),
        ("@src/main.rs, and more", vec!["src/main.rs"]),
        ("see @\"odd @ name.md\"", vec!["odd @ name.md"]),
        (
            "@ドキュメント/はじめに.md",
            vec!["ドキュメント/はじめに.md"],
        ),
        ("someone@example.com and a bare @ sign", vec![]),
    ] {
        assert_eq!(mentioned(draft), paths, "{draft}");
    }
}
