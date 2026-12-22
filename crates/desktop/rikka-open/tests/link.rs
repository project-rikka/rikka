use rikka_open::{Error, Link};

#[test]
fn web_and_mail_links_are_followed() {
    let cases = [
        ("https://example.com/a?b=c#d", "https://example.com/a?b=c#d"),
        ("  HTTP://example.com ", "HTTP://example.com"),
        ("https://例え.jp/パス", "https://例え.jp/パス"),
        ("mailto:a@example.com", "mailto:a@example.com"),
        (
            "https://example.com/\" --new-window \\x",
            "https://example.com/%22%20--new-window%20%5Cx",
        ),
    ];
    for (text, expected) in cases {
        let link = Link::parse(text).unwrap_or_else(|error| panic!("{text:?}: {error}"));
        assert_eq!(link.as_str(), expected);
    }
}

#[test]
fn links_never_reach_files_or_other_programs() {
    for text in [
        "",
        "example.com",
        "/home/a/evil.desktop",
        "-c",
        "file:///home/a/evil.desktop",
        "FILE:///etc/passwd",
        "smb://attacker/share/run.exe",
        "\\\\attacker\\share\\run.exe",
        "vscode://extension/install",
        "javascript:alert(1)",
        "data:text/html,hi",
        "https:",
        "https:example.com",
        "https:\\\\example.com",
        "https://example.com/\nfile:///etc/passwd",
        "https://example.com/\0",
    ] {
        assert!(
            matches!(Link::parse(text), Err(Error::RefusedLink { .. })),
            "{text:?}"
        );
    }
}
