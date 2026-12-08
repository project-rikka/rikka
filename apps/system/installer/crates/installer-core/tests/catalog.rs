use installer_core::{Catalog, Error};

#[test]
fn malformed_catalog_is_refused() {
    for json in [
        "",
        "[]",
        r#"{"base": {"name": "Rikka"}}"#,
        r#"{"components": {"base": {"name": "Rikka"}}}"#,
    ] {
        assert!(
            matches!(Catalog::parse(json), Err(Error::Catalog(_))),
            "{json}"
        );
    }
}
