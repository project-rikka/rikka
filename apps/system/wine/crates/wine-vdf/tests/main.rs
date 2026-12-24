mod damaged;

use wine_vdf::{Error, Value, parse};

const TOOL_MANIFEST: &str = r#""manifest"
{
  "version" "2"
  "commandline" "/proton %verb%"
  "require_tool_appid" "4183110"
  "use_sessions" "1"
  "compatmanager_layer_name" "proton"
}
"#;

const COMPATIBILITY_TOOL: &str = r#""compatibilitytools"
{
  "compat_tools"
  {
    "GE-Proton11-19" // Internal name of this tool
    {
      // Can register this tool with Steam in two ways:
      "install_path" "."

      "display_name" "GE-Proton11-19"

      "from_oslist"  "windows"
      "to_oslist"    "linux"
    }
  }
}
"#;

#[test]
fn reads_proton_tool_manifest() {
    let root = parse(TOOL_MANIFEST).unwrap();
    let manifest = root.section("manifest").unwrap();
    assert_eq!(manifest.text("commandline"), Some("/proton %verb%"));
    assert_eq!(manifest.text("REQUIRE_TOOL_APPID"), Some("4183110"));
    assert_eq!(manifest.text("missing"), None);
}

#[test]
fn reads_compatibility_tool_with_comments() {
    let root = parse(COMPATIBILITY_TOOL).unwrap();
    let tools = root
        .section("compatibilitytools")
        .and_then(|section| section.section("compat_tools"))
        .unwrap();
    let (name, tool) = tools.sections().next().unwrap();
    assert_eq!(name, "GE-Proton11-19");
    assert_eq!(tool.text("display_name"), Some("GE-Proton11-19"));
    assert_eq!(tool.text("to_oslist"), Some("linux"));
}

#[test]
fn reads_escapes_bare_words_and_conditions() {
    let root = parse("key \"a\\\"b\\\\c\" [$WIN32]\nbare value\nnested { inner \"x\" }").unwrap();
    assert_eq!(root.text("key"), Some("a\"b\\c"));
    assert_eq!(root.text("bare"), Some("value"));
    assert_eq!(
        root.get("nested"),
        Some(&Value::Section(parse("inner x").unwrap()))
    );
}

#[test]
fn reports_malformed_documents() {
    for (text, expected) in [
        ("\"open\"\n{\n\"a\" \"b\"", Error::Unclosed { line: 2 }),
        ("\"a\" \"b\n", Error::Unterminated { line: 1 }),
        ("\"lonely\"", Error::Missing { line: 1 }),
        (
            "}",
            Error::Unexpected {
                line: 1,
                found: "}".to_owned(),
            },
        ),
        (
            "a /b",
            Error::Unexpected {
                line: 1,
                found: "/".to_owned(),
            },
        ),
    ] {
        assert_eq!(parse(text), Err(expected), "{text:?}");
    }
    let deep = "a {".repeat(80) + &"}".repeat(80);
    assert_eq!(parse(&deep), Err(Error::Depth(64)));
}
