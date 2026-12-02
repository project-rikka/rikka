use rikka_mime::MimeType;

#[test]
fn parse_rejects_invalid_type() {
    for broken in [
        "image",
        "/png",
        "image/",
        "im age/png",
        "../png",
        "image/.png",
    ] {
        assert_eq!(MimeType::parse(broken), None, "{broken}");
    }
}
