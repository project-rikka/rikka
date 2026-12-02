use ade_mcp::{Catalog, Server, Stdio};

#[test]
fn empty_catalog_removes_file() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let path = Catalog::path_in(folder.path());

    Catalog::from_servers([Server::new("github", Stdio::new("npx"))])
        .write(&path)
        .expect("file should be written");
    assert!(path.exists());
    assert_eq!(Catalog::read(&path).unwrap().servers().len(), 1);

    Catalog::new()
        .write(&path)
        .expect("empty catalog should be written");
    assert!(!path.exists());
    assert!(
        Catalog::read(&path)
            .expect("empty result should not be an error")
            .is_empty()
    );
}

#[test]
fn unknown_keys_survive_write() {
    let json = r#"{
      "$schema": "https://example.invalid/mcp.json",
      "inputs": [{ "id": "token", "type": "promptString" }],
      "mcpServers": {
        "github": {
          "command": "npx",
          "description": "the one at work",
          "alwaysAllow": ["search"]
        }
      }
    }"#;

    let again = Catalog::from_json(json)
        .expect("catalog should parse")
        .to_json();

    assert!(again.contains("$schema"), "{again}");
    assert!(again.contains("promptString"), "{again}");
    assert!(again.contains("the one at work"), "{again}");
    assert!(again.contains("alwaysAllow"), "{again}");
    assert_eq!(
        Catalog::from_json(&again).unwrap(),
        Catalog::from_json(json).unwrap()
    );
}

#[test]
fn malformed_file_is_error() {
    assert!(Catalog::from_json("not json at all").is_err());
    assert!(
        Catalog::from_json("   ")
            .expect("empty file should parse as empty catalog")
            .is_empty()
    );
}
