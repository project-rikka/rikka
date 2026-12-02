use nixpkgs_search::{Cancel, Error, Nixpkgs};

use crate::support::Nix;

const SYSTEM: &str = "x86_64-linux";

fn nixpkgs() -> Nixpkgs {
    Nixpkgs::open(SYSTEM, &Cancel::new()).expect("failed to open nixpkgs")
}

#[test]
fn lookup_escapes_attribute_strings() {
    let nix = Nix::with_stdout(b"[]");

    let packages = nixpkgs()
        .lookup(
            &[
                r#"a" ++ import "/etc/shadow"#,
                "${pkgs.hello}",
                "two\nlines",
            ],
            &Cancel::new(),
        )
        .expect("lookup failed");

    assert!(packages.is_empty());
    let arguments = nix.arguments();
    assert!(
        arguments.contains(r#"[ "a\" ++ import \"/etc/shadow" "\${pkgs.hello}" "two\nlines" ])"#),
        "{arguments}"
    );
}

#[test]
fn failure_reports_innermost_nix_error() {
    let opened = {
        let _nix = Nix::with_stdout(b"x86_64-linux");
        nixpkgs()
    };
    let _nix = Nix::failing(
        "error:\n       … while calling the 'throw' builtin\n         at «string»:1:7:\n\n       error: no such attribute\n"
            .as_bytes(),
    );

    let result = opened.lookup(&["missing"], &Cancel::new());

    assert!(
        matches!(&result, Err(Error::Failed(message)) if message == "no such attribute"),
        "{result:?}"
    );
}
