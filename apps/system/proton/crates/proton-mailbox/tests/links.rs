use proton_mailbox::Link;

#[test]
fn links_open_only_web_and_mail() {
    match Link::parse(" https://example.com/path?q=1 ") {
        Some(Link::Web(url)) => assert_eq!(url.as_str(), "https://example.com/path?q=1"),
        other => panic!("{other:?}"),
    }
    match Link::parse(
        "mailto:ana@proton.me,bo@proton.me?cc=cy@proton.me&Subject=Hi%20there&body=line%0Anext",
    ) {
        Some(Link::Compose(draft)) => {
            assert_eq!(draft.to, "ana@proton.me, bo@proton.me");
            assert_eq!(draft.cc, "cy@proton.me");
            assert_eq!(draft.subject, "Hi there");
            assert_eq!(draft.body, "line\nnext");
        }
        other => panic!("{other:?}"),
    }
    for refused in [
        "javascript:alert(1)",
        "/relative",
        "file:///etc/passwd",
        "cid:logo",
    ] {
        assert!(Link::parse(refused).is_none(), "{refused}");
    }
}
