use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let package = env::var("CARGO_PKG_NAME").expect("CARGO_PKG_NAME is set for build scripts");
    let bindings = env::var_os("RIKKA_RUST_BINDINGS")
        .map(PathBuf::from)
        .expect("RIKKA_RUST_BINDINGS names the generated bindings")
        .join(&package);
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
    let entries = fs::read_dir(&bindings)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", bindings.display()));
    for entry in entries {
        let source = entry.expect("failed to list the bindings").path();
        let name = source.file_name().expect("listed entries have names");
        fs::copy(&source, out.join(name))
            .unwrap_or_else(|error| panic!("failed to copy {}: {error}", source.display()));
    }
    let links = fs::read_to_string(out.join("links")).expect("failed to read the linked libraries");
    println!("cargo:rustc-link-search=native={}", out.display());
    for library in links.lines() {
        println!("cargo:rustc-link-lib={library}");
    }
}
