use rikka_nix_edit::{AttrPath, IntoAttrPath};

#[test]
fn rejects_dynamic_attr_path() {
    for text in [
        "",
        "a.",
        ".a",
        "a = 1; b",
        "a.${b}",
        r#"a."${b}""#,
        "a b",
        "a; } // { b",
    ] {
        assert!(AttrPath::parse(text).is_err(), "{text}");
    }
    assert!(Vec::<String>::new().into_attr_path().is_err());
}
