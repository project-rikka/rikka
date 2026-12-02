use browser_pages::{registrable_site, web_host, web_site};

#[test]
fn hosts_and_sites_come_from_web_addresses_only() {
    let cases = [
        (
            "https://WWW.Shop.Example.co.uk./cart?x=1",
            Some("www.shop.example.co.uk"),
            Some("shop.example.co.uk"),
            Some("example.co.uk"),
        ),
        (
            "http://localhost:8080/",
            Some("localhost"),
            Some("localhost"),
            Some("localhost"),
        ),
        (
            "https://192.168.0.1/",
            Some("192.168.0.1"),
            Some("192.168.0.1"),
            Some("192.168.0.1"),
        ),
        ("file:///home/a/page.html", None, None, None),
        ("about:blank", None, None, None),
        ("not a url", None, None, None),
    ];
    for (url, host, site, registrable) in cases {
        assert_eq!(web_host(url).as_deref(), host, "{url}");
        assert_eq!(web_site(url).as_deref(), site, "{url}");
        assert_eq!(registrable_site(url).as_deref(), registrable, "{url}");
    }
}
