use twitter_web::{SourceError, Transaction, entry_script, sign_module_import, static_imports};

use crate::support::data;

fn transaction() -> Transaction {
    Transaction::from_sources(&data("x-home.html"), &data("sign-module.js"))
        .expect("sources describe a transaction")
}

#[test]
fn transaction_ids_match_the_reference_generator() {
    let cases = [
        (
            "GET",
            "/i/api/graphql/tj7MjXSJlkhQxs0kVJHQWw/HomeTimeline",
            1_765_700_000_000,
            0,
            "AE3LWVawhxIYKT57a/zaL0cdLIAuZE/WZnBAh0aCGqssoKGf03COFTWDHSFbbv/U9DAO7wQhi22AWbj2qKffCg6wZ+ZvAw",
        ),
        (
            "post",
            "/i/api/graphql/6RZkBTvi5m6wHTjLwhrE4Q/CreateTweet",
            1_765_700_123_456,
            171,
            "q+Zg8v0bLLmzgpXQwFdxhOy2hyuFz+R9zdvrLO0psQCHCwo0eNslvp4otorwxVR/XwClRK/P61Q9X4nsoEMPv0qlkcswqA",
        ),
    ];
    let transaction = transaction();
    for (method, path, now, random, expected) in cases {
        assert_eq!(
            transaction.id(method, path, now, random),
            expected,
            "{method} {path}"
        );
    }
}

#[test]
fn missing_sources_are_reported() {
    assert_eq!(
        Transaction::from_sources("<html></html>", &data("sign-module.js")),
        Err(SourceError::NoKey)
    );
    assert_eq!(
        Transaction::from_sources(&data("x-home.html"), "no indices here"),
        Err(SourceError::NoIndices)
    );
}

#[test]
fn bundle_discovery_follows_imports_to_the_sign_module() {
    let home = r#"<script src="https://abs.twimg.com/x-web/x-web/entry-client-Ab1.js" type="module"></script>"#;
    let entry = entry_script(home).expect("an entry script");
    assert_eq!(
        entry,
        "https://abs.twimg.com/x-web/x-web/entry-client-Ab1.js"
    );
    let imports = static_imports(
        &entry,
        r#"import{a}from"./assets/One.js";import{b}from"./assets/Two.js";"#,
    );
    assert_eq!(
        imports,
        [
            "https://abs.twimg.com/x-web/x-web/assets/One.js",
            "https://abs.twimg.com/x-web/x-web/assets/Two.js"
        ]
    );
    let module = "x(()=>import(`./Sign-9.js`).then(e=>e.default()))";
    assert_eq!(
        sign_module_import(&imports[0], module).as_deref(),
        Some("https://abs.twimg.com/x-web/x-web/assets/Sign-9.js")
    );
    assert_eq!(
        sign_module_import(&imports[0], "import(`./Other.js`)"),
        None
    );
}
