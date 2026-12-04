use std::path::{Path, PathBuf};

use nixpkgs_search::{Cancel, Options};

use crate::support::Nix;

const SYSTEM: &str = "x86_64-linux";

fn nixpkgs(root: &Path, program: &str) -> PathBuf {
    let source = root.join(program);
    let index = source.join("share/doc/nixos");
    std::fs::create_dir_all(&index).expect("the options folder");
    let options = format!(
        r#"{{
            "programs.{program}.enable": {{ "description": "Whether to enable {program}." }},
            "programs.{program}.package": {{
                "description": "",
                "default": {{ "_type": "literalExpression", "text": "pkgs.{program}" }}
            }}
        }}"#
    );
    std::fs::write(index.join("options.json"), options).expect("options.json");
    source
}

fn open(source: &Path, cache: &Path) -> (Options, String) {
    let nix = Nix::with_stdout(source.display().to_string().as_bytes());
    let options = Options::open(SYSTEM, cache, &Cancel::new()).expect("options open");
    (options, nix.arguments())
}

#[test]
fn options_are_evaluated_once_per_nixpkgs_source() {
    let root = tempfile::tempdir().expect("a folder");
    let cache = root.path().join("cache");
    let first = nixpkgs(root.path(), "foo");
    let second = nixpkgs(root.path(), "bar");
    let cases = [
        ("a cold cache evaluates", &first, "foo", true),
        ("the same source reads the cache", &first, "foo", false),
        ("a new source evaluates again", &second, "bar", true),
    ];
    for (case, source, program, evaluates) in cases {
        let (options, arguments) = open(source, &cache);

        assert_eq!(
            options.installed_package(&format!("programs.{program}.enable")),
            Some(program),
            "{case}"
        );
        assert_eq!(
            arguments.lines().any(|argument| argument == "build"),
            evaluates,
            "{case}: {arguments}"
        );
    }

    for cached in std::fs::read_dir(&cache).expect("the cache").flatten() {
        std::fs::write(cached.path(), b"garbage").expect("a broken cache");
    }
    let (options, arguments) = open(&second, &cache);
    assert_eq!(
        options.installed_package("programs.bar.enable"),
        Some("bar")
    );
    assert!(arguments.lines().any(|argument| argument == "build"));
}
