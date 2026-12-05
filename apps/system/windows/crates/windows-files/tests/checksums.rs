use windows_files::Checksums;

#[test]
fn listing_formats_resolve() {
    let listing = "aaaa  GE-Proton11-16-x86_64.tar.gz\nbbbb *SteamLinuxRuntime_4.tar.xz\n\ncccc  other.tar.xz\n";
    let cases = [
        ("GE-Proton11-16-x86_64.tar.gz", Some("aaaa")),
        ("SteamLinuxRuntime_4.tar.xz", Some("bbbb")),
        ("other.tar.xz", Some("cccc")),
        ("missing.tar.xz", None),
    ];
    for (file, expected) in cases {
        assert_eq!(Checksums::new(listing).digest(file), expected, "{file}");
    }
}
