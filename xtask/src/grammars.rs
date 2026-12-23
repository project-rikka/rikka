use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::{host, web};

const PINS: &str = "nix/packages/grammars.json";

const QUERIES: &str = "crates/ui/rikka-syntax/src/generated/queries.rs";

const SCRATCH: &str = "target/xtask/grammars";

const RAW_STRING_END: &str = "\"#####";

const SOURCES: [(&str, &str, &str); 34] = [
    (
        "BASH_HIGHLIGHTS",
        "tree-sitter-bash",
        "queries/highlights.scm",
    ),
    ("C_HIGHLIGHTS", "tree-sitter-c", "queries/highlights.scm"),
    (
        "CPP_HIGHLIGHTS",
        "tree-sitter-cpp",
        "queries/highlights.scm",
    ),
    (
        "C_SHARP_HIGHLIGHTS",
        "tree-sitter-c-sharp",
        "queries/highlights.scm",
    ),
    (
        "CSS_HIGHLIGHTS",
        "tree-sitter-css",
        "queries/highlights.scm",
    ),
    (
        "DIFF_HIGHLIGHTS",
        "tree-sitter-diff",
        "queries/highlights.scm",
    ),
    ("GO_HIGHLIGHTS", "tree-sitter-go", "queries/highlights.scm"),
    (
        "HTML_HIGHLIGHTS",
        "tree-sitter-html",
        "queries/highlights.scm",
    ),
    (
        "HTML_INJECTIONS",
        "tree-sitter-html",
        "queries/injections.scm",
    ),
    (
        "JAVA_HIGHLIGHTS",
        "tree-sitter-java",
        "queries/highlights.scm",
    ),
    (
        "JAVASCRIPT_HIGHLIGHTS",
        "tree-sitter-javascript",
        "queries/highlights.scm",
    ),
    (
        "JAVASCRIPT_JSX_HIGHLIGHTS",
        "tree-sitter-javascript",
        "queries/highlights-jsx.scm",
    ),
    (
        "JAVASCRIPT_INJECTIONS",
        "tree-sitter-javascript",
        "queries/injections.scm",
    ),
    (
        "JSON_HIGHLIGHTS",
        "tree-sitter-json",
        "queries/highlights.scm",
    ),
    (
        "LUA_HIGHLIGHTS",
        "tree-sitter-lua",
        "queries/highlights.scm",
    ),
    (
        "LUA_INJECTIONS",
        "tree-sitter-lua",
        "queries/injections.scm",
    ),
    (
        "MARKDOWN_HIGHLIGHTS",
        "tree-sitter-md",
        "tree-sitter-markdown/queries/highlights.scm",
    ),
    (
        "MARKDOWN_INJECTIONS",
        "tree-sitter-md",
        "tree-sitter-markdown/queries/injections.scm",
    ),
    (
        "MARKDOWN_INLINE_HIGHLIGHTS",
        "tree-sitter-md",
        "tree-sitter-markdown-inline/queries/highlights.scm",
    ),
    (
        "MARKDOWN_INLINE_INJECTIONS",
        "tree-sitter-md",
        "tree-sitter-markdown-inline/queries/injections.scm",
    ),
    (
        "NIX_HIGHLIGHTS",
        "tree-sitter-nix",
        "queries/highlights.scm",
    ),
    (
        "NIX_INJECTIONS",
        "tree-sitter-nix",
        "queries/injections.scm",
    ),
    (
        "PHP_HIGHLIGHTS",
        "tree-sitter-php",
        "queries/highlights.scm",
    ),
    (
        "PHP_INJECTIONS",
        "tree-sitter-php",
        "queries/injections.scm",
    ),
    (
        "PYTHON_HIGHLIGHTS",
        "tree-sitter-python",
        "queries/highlights.scm",
    ),
    (
        "RUBY_HIGHLIGHTS",
        "tree-sitter-ruby",
        "queries/highlights.scm",
    ),
    (
        "RUST_HIGHLIGHTS",
        "tree-sitter-rust",
        "queries/highlights.scm",
    ),
    (
        "RUST_INJECTIONS",
        "tree-sitter-rust",
        "queries/injections.scm",
    ),
    (
        "SQL_HIGHLIGHTS",
        "tree-sitter-sequel",
        "queries/highlights.scm",
    ),
    (
        "STARLARK_HIGHLIGHTS",
        "tree-sitter-starlark",
        "queries/highlights.scm",
    ),
    (
        "STARLARK_INJECTIONS",
        "tree-sitter-starlark",
        "queries/injections.scm",
    ),
    (
        "TOML_HIGHLIGHTS",
        "tree-sitter-toml-ng",
        "queries/highlights.scm",
    ),
    (
        "TYPESCRIPT_HIGHLIGHTS",
        "tree-sitter-typescript",
        "queries/highlights.scm",
    ),
    (
        "YAML_HIGHLIGHTS",
        "tree-sitter-yaml",
        "queries/highlights.scm",
    ),
];

#[derive(Debug, Deserialize)]
struct Pin {
    version: String,
    checksum: String,
}

pub(crate) fn queries(workspace: &Path) -> Result<()> {
    let pins: BTreeMap<String, Pin> = host::read_json(&workspace.join(PINS))?;
    let scratch = workspace.join(SCRATCH);
    host::reset_dir(&scratch)?;
    let mut folders = BTreeMap::new();
    for (name, pin) in &pins {
        folders.insert(name.as_str(), unpack(&scratch, name, pin)?);
    }
    let mut module = String::new();
    for (constant, grammar, path) in SOURCES {
        let Some(folder) = folders.get(grammar) else {
            bail!("{PINS} does not pin {grammar}");
        };
        let text = host::read(&folder.join(path))?;
        if text.contains(RAW_STRING_END) {
            bail!("{path} of {grammar} ends the raw string it is embedded in");
        }
        writeln!(
            module,
            "pub(crate) const {constant}: &str = r#####\"{text}\"#####;\n"
        )?;
    }
    let output = workspace.join(QUERIES);
    host::write(&output, format!("{}\n", module.trim_end()))?;
    host::remove(&scratch)?;
    println!("wrote {}", output.display());
    Ok(())
}

fn unpack(scratch: &Path, name: &str, pin: &Pin) -> Result<PathBuf> {
    let stem = format!("{name}-{}", pin.version);
    let archive = scratch.join(format!("{stem}.crate"));
    let url = format!("https://static.crates.io/crates/{name}/{stem}.crate");
    host::write(&archive, web::bytes(&url)?)?;
    let found = host::sha256_file(&archive)?;
    if found != pin.checksum {
        bail!("{url} has the SHA-256 {found} instead of {}", pin.checksum);
    }
    let mut command = host::clean_command(&host::require("tar")?);
    command
        .args(["--extract", "--gzip", "--file"])
        .arg(&archive)
        .arg("--directory")
        .arg(scratch);
    host::run(&mut command)?;
    Ok(scratch.join(stem))
}
