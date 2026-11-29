use std::path::Path;

use crate::error::{Result, io};

pub(crate) fn copy_tree(source: &Path, target: &Path) -> Result<()> {
    std::fs::create_dir_all(target).map_err(io("create", target))?;
    for entry in std::fs::read_dir(source).map_err(io("list", source))? {
        let from = entry.map_err(io("list", source))?.path();
        let Some(name) = from.file_name() else {
            continue;
        };
        let to = target.join(name);
        let metadata = std::fs::metadata(&from).map_err(io("inspect", &from))?;
        if metadata.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(io("copy", &from))?;
            std::fs::set_permissions(&to, metadata.permissions())
                .map_err(io("set the mode of", &to))?;
        }
    }
    Ok(())
}
