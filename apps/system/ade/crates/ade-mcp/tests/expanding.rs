use std::collections::BTreeMap;

use ade_mcp::{Error, Http, Server, Stdio, Transport};

fn environment() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("TOKEN", "hunter2"),
        ("HOME", "/home/someone"),
        ("EMPTY", ""),
    ])
}

fn filled(server: &Server) -> Result<Server, Error> {
    let environment = environment();
    server.expanded(|name| environment.get(name).map(|value| (*value).to_owned()))
}

#[test]
fn references_expand_with_fallbacks() {
    let cases = [
        ("${TOKEN}", "hunter2"),
        ("Bearer ${TOKEN}", "Bearer hunter2"),
        ("${HOME}/src:${TOKEN}", "/home/someone/src:hunter2"),
        ("${MISSING:-plan b}", "plan b"),
        ("${EMPTY:-fallback}", "fallback"),
        ("${TOKEN:-unused}", "hunter2"),
        ("$TOKEN", "$TOKEN"),
        ("${not a name}", "${not a name}"),
        ("${UNCLOSED", "${UNCLOSED"),
        ("plain", "plain"),
    ];

    for (input, expected) in cases {
        let server = Server::new(
            "one",
            Http::new("https://example.invalid").with_header("X", input),
        );
        let expanded = filled(&server).expect("every reference should resolve");
        let Transport::Http(http) = expanded.transport() else {
            panic!("it stays remote");
        };
        assert_eq!(http.headers()["X"], expected, "{input}");
    }
}

#[test]
fn missing_references_are_all_reported() {
    let server = Server::new(
        "github",
        Stdio::new("npx")
            .variable("A", "${FIRST_MISSING}")
            .variable("B", "${SECOND_MISSING} and ${FIRST_MISSING}"),
    );

    match filled(&server) {
        Err(Error::Unset { names }) => {
            assert_eq!(names, ["FIRST_MISSING", "SECOND_MISSING"]);
        }
        other => panic!("{other:?}"),
    }
}
