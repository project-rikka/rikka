use std::net::SocketAddr;

use rikka_nt_http::{Head, Prefix, Url};

fn url(target: &str, host: &str) -> Url {
    let text = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");
    let (head, _) = Head::parse(text.as_bytes()).unwrap().unwrap();
    Url::of(&head, SocketAddr::from(([127, 0, 0, 1], 8080))).unwrap()
}

#[test]
fn urls_are_written_in_one_way() {
    let cases = [
        ("/", "Host:8080", ("host", 8080, "/", "")),
        (
            "/a%20b/%E3%81%82?q=%20",
            "h",
            ("h", 8080, "/a b/あ", "?q=%20"),
        ),
        ("/a/./b/../c/", "h:1", ("h", 1, "/a/c/", "")),
        ("/../../x/..", "h", ("h", 8080, "/", "")),
        ("/a%2f..%5cb", "h", ("h", 8080, "/b", "")),
        ("http://Other:81?q", "h", ("other", 81, "/", "?q")),
        ("/", "[::1]:8080", ("[::1]", 8080, "/", "")),
        ("/", "", ("127.0.0.1", 8080, "/", "")),
        ("*", "h", ("h", 8080, "/", "")),
    ];
    for (target, host, (name, port, path, query)) in cases {
        let found = url(target, host);
        let found = (
            found.host.as_str(),
            found.port,
            found.path.as_str(),
            found.query.as_str(),
        );
        assert_eq!(found, (name, port, path, query), "{target} at {host:?}");
    }
}

#[test]
fn the_closest_prefix_gets_the_request() {
    let prefixes = [
        "http://*:8080/",
        "http://localhost:8080/",
        "http://localhost:8080/app/",
        "http://127.0.0.1:8080/",
        "http://[::1]:8080/",
        "http://+:8080/first/",
        "http://localhost:81/app/deeper/",
    ];
    let cases = [
        ("/", "elsewhere", Some("http://*:8080/")),
        ("/", "LocalHost:8080", Some("http://localhost:8080/")),
        ("/App/x", "localhost", Some("http://localhost:8080/app/")),
        ("/app", "localhost", Some("http://localhost:8080/app/")),
        ("/apple", "localhost", Some("http://localhost:8080/")),
        ("/x", "127.0.0.1", Some("http://127.0.0.1:8080/")),
        ("/x", "[0:0::1]", Some("http://[::1]:8080/")),
        ("/first/x", "localhost", Some("http://+:8080/first/")),
    ];
    for (target, host, wanted) in cases {
        let url = url(target, host);
        let ranked = prefixes
            .iter()
            .filter_map(|text| Some((Prefix::parse(text).unwrap().rank(&url, 8080)?, *text)));
        let found = ranked.max_by_key(|(rank, _)| *rank);
        assert_eq!(found.map(|(_, text)| text), wanted, "{target} at {host}");
    }
}

#[test]
fn prefixes_need_a_scheme_a_host_and_a_path() {
    for text in [
        "",
        "http://",
        "http:///",
        "http://host:80",
        "ftp://host/",
        "http://h:x/",
    ] {
        assert_eq!(Prefix::parse(text), None, "{text:?}");
    }
    let local = [
        "http://localhost:1/",
        "http://127.0.0.2:1/",
        "http://[::1]/",
    ];
    let open = [
        "http://+:1/",
        "http://*:1/",
        "http://192.0.2.1:1/",
        "http://h:1/",
    ];
    for (texts, is_local) in [(local.as_slice(), true), (open.as_slice(), false)] {
        for text in texts {
            assert_eq!(Prefix::parse(text).unwrap().is_local(), is_local, "{text}");
        }
    }
}
