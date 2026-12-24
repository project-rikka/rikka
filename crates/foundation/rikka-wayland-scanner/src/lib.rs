mod code;
mod context;
mod enums;
mod error;
mod generate;
mod handle;
mod incoming;
mod interface;
mod model;
mod names;
mod parse;
mod proxy;
mod side;
mod types;

use std::path::{Path, PathBuf};

pub use crate::error::{Error, Result};
use crate::generate::Emission;
pub use crate::model::{Arg, ArgKind, Entry, Enum, Interface, Message, Protocol};

/// Every protocol definition under `folder`, in the order of their paths.
///
/// # Errors
///
/// Fails when a folder cannot be read.
pub fn protocols(folder: &Path) -> Result<Vec<PathBuf>> {
    let failed = |source| Error::Read {
        path: folder.to_owned(),
        source,
    };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.is_dir() {
            found.extend(protocols(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "xml") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

pub fn shared(protocols: &[impl AsRef<Path>], runtime: &str) -> Result<String> {
    generate::emit(&read(protocols)?, runtime, Emission::Shared)
}

pub fn server(protocols: &[impl AsRef<Path>], runtime: &str, shared: &str) -> Result<String> {
    generate::emit(&read(protocols)?, runtime, Emission::Server { shared })
}

pub fn client(protocols: &[impl AsRef<Path>], runtime: &str, shared: &str) -> Result<String> {
    generate::emit(&read(protocols)?, runtime, Emission::Client { shared })
}

/// What the protocol definitions at `protocols` declare.
///
/// # Errors
///
/// Fails when a file cannot be read or defines no valid protocol.
pub fn read(protocols: &[impl AsRef<Path>]) -> Result<Vec<Protocol>> {
    protocols
        .iter()
        .map(|path| parse::protocol(path.as_ref()))
        .collect()
}
