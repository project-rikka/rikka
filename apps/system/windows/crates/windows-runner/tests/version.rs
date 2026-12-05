use windows_runner::Version;

#[test]
fn versions_order_naturally() {
    let newer = [
        ("11-16", "11-9"),
        ("11-1", "10-25"),
        ("10.0-30", "10.0-2F"),
        ("10.0-2F", "10.0-2E"),
        ("11.0-2e", "11.0-2"),
        ("11.0-20261015-slr", "11.0-20261014-slr"),
        ("10.0-37-HDR", "10.0-37"),
    ];

    for (newer, older) in newer {
        assert!(
            Version::new(newer) > Version::new(older),
            "{newer} > {older}"
        );
    }
    assert_eq!(Version::new("11.0-2E"), Version::new("11.0-2e"));
    assert_eq!(Version::new("11.0-018"), Version::new("11.0-18"));
}
