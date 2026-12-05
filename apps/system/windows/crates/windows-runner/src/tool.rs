use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use windows_vdf::{CompatibilityTool, ToolManifest};

use crate::error::{Defect, Error, Result};

const TOOL_MANIFEST: &str = "toolmanifest.vdf";

const COMPATIBILITY_TOOL: &str = "compatibilitytool.vdf";

pub(crate) const PROTON: &str = "proton";

const EXECUTABLE: u32 = 0o111;

#[derive(Debug)]
pub(crate) struct Tool {
    pub(crate) manifest: ToolManifest,
    pub(crate) compatibility: Vec<CompatibilityTool>,
}

pub(crate) fn inspect(folder: &Path) -> Result<Tool> {
    let manifest_path = folder.join(TOOL_MANIFEST);
    let manifest = match fs::read_to_string(&manifest_path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(Error::not_tool(folder, Defect::MissingManifest));
        }
        Err(error) => return Err(Error::io(&manifest_path)(error)),
        Ok(text) => text.parse().map_err(|source| Error::Manifest {
            path: manifest_path.clone(),
            source,
        })?,
    };

    let proton = folder.join(PROTON);
    match fs::metadata(&proton) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(Error::not_tool(folder, Defect::MissingProton));
        }
        Err(error) => return Err(Error::io(&proton)(error)),
        Ok(metadata) if !metadata.is_file() => {
            return Err(Error::not_tool(folder, Defect::MissingProton));
        }
        Ok(metadata) if metadata.permissions().mode() & EXECUTABLE == 0 => {
            return Err(Error::not_tool(folder, Defect::ProtonNotExecutable));
        }
        Ok(_) => {}
    }

    let compatibility_path = folder.join(COMPATIBILITY_TOOL);
    let compatibility = match fs::read_to_string(&compatibility_path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(Error::io(&compatibility_path)(error)),
        Ok(text) => CompatibilityTool::parse_list(&text).map_err(|source| Error::Manifest {
            path: compatibility_path.clone(),
            source,
        })?,
    };

    Ok(Tool {
        manifest,
        compatibility,
    })
}

pub(crate) fn single_folder(staging: &Path) -> Result<PathBuf> {
    let entries = fs::read_dir(staging)
        .map_err(Error::io(staging))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Error::io(staging))?;
    let [entry] = entries.as_slice() else {
        return Err(Error::not_tool(staging, Defect::TopLevel(entries.len())));
    };
    let kind = entry.file_type().map_err(Error::io(&entry.path()))?;
    if !kind.is_dir() {
        return Err(Error::not_tool(&entry.path(), Defect::NotFolder));
    }
    Ok(entry.path())
}
