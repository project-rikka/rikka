mod emit;
mod error;
mod list;
mod punycode;

use std::path::PathBuf;

use error::{Error, Result};

const LIST: &str = "data/public_suffix_list.dat";

fn main() -> Result<()> {
    println!("cargo::rerun-if-changed={LIST}");
    println!("cargo::rerun-if-changed=build");
    let text = std::fs::read_to_string(LIST).map_err(|source| Error::Read {
        path: LIST.into(),
        source,
    })?;
    let rules = list::parse(&text)?;
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or(Error::Environment)?);
    let output = output.join("rules.rs");
    std::fs::write(&output, emit::table(&rules)).map_err(|source| Error::Write {
        path: output,
        source,
    })
}
