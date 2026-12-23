use browser_engine_settings::{ColorScheme, EngineSettings, Spellcheck};
use rikka_web::{
    Autoplay, CookiePolicy, DnsOverHttps, Endpoint, ManualProxy, PermissionKind, Proxy,
};
use serde_json::json;

#[test]
fn stored_document_keeps_its_names() {
    let document = json!({
        "block_ads": false,
        "unblocked_sites": ["example.com"],
        "cookies": "reject-all",
        "dns_over_https": {"preferred": "https://dns.quad9.net/dns-query"},
        "proxy": {"manual": {
            "http": {"host": "proxy.test", "port": 3128},
            "https": null,
            "socks": null,
            "bypass": ["localhost"]
        }},
        "page_languages": ["ja", "en"],
        "autoplay": "allowed",
        "color_scheme": "dark",
        "spellcheck": {"enabled": false, "dictionaries": ["en-US"]},
        "user_style": "a { color: red }",
        "blocked_permissions": ["location", "notifications"]
    });
    let expected = EngineSettings {
        block_ads: false,
        unblocked_sites: vec!["example.com".into()],
        cookies: CookiePolicy::RejectAll,
        dns_over_https: DnsOverHttps::Preferred("https://dns.quad9.net/dns-query".into()),
        proxy: Proxy::Manual(ManualProxy {
            http: Some(Endpoint::new("proxy.test", 3128)),
            bypass: vec!["localhost".into()],
            ..ManualProxy::default()
        }),
        page_languages: vec!["ja".into(), "en".into()],
        autoplay: Autoplay::Allowed,
        color_scheme: ColorScheme::Dark,
        spellcheck: Spellcheck {
            enabled: false,
            dictionaries: vec!["en-US".into()],
        },
        user_style: "a { color: red }".into(),
        blocked_permissions: vec![PermissionKind::Location, PermissionKind::Notifications],
    };
    let decoded: EngineSettings = serde_json::from_value(document.clone()).expect("a document");
    assert_eq!(decoded, expected);
    assert_eq!(serde_json::to_value(&expected).expect("encodes"), document);
}
