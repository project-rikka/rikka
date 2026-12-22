use browser_pages::OutsideAddress;

#[test]
fn only_addresses_of_other_apps_leave_the_browser() {
    for handed in ["mailto:ana@example.com", "steam://run/10", "tel:+123"] {
        let address = OutsideAddress::parse(handed).expect(handed);
        assert_eq!(address.as_str(), handed);
        assert_eq!(address.shown(), handed);
    }
    for kept in [
        "file:///home/ana/Downloads/setup.desktop",
        "FILE:///etc/passwd",
        " file:///etc/passwd",
        "/etc/passwd",
        "setup.exe",
        "--help",
        "javascript:alert(1)",
        "data:text/html,x",
        "rikka://settings",
        "",
    ] {
        assert_eq!(OutsideAddress::parse(kept), None, "{kept:?}");
    }
}

#[test]
fn a_long_address_still_shows_its_scheme() {
    let address = OutsideAddress::parse(&format!("app:{}", "あ".repeat(500))).expect("an address");
    let shown = address.shown();
    assert!(shown.starts_with("app:") && shown.ends_with('…'));
    assert!(shown.chars().count() < 130);
}
