use std::fs;
use std::path::{Component, Path, PathBuf};

pub(crate) fn folder_of(file: &Path) -> std::io::Result<PathBuf> {
    let file = std::path::absolute(file)?;
    Ok(file.parent().map_or_else(PathBuf::new, Path::to_path_buf))
}

pub(crate) fn common_folder<'a>(files: impl IntoIterator<Item = &'a Path>) -> PathBuf {
    let mut shared: Option<Vec<Component<'a>>> = None;
    for file in files {
        let folder: Vec<Component<'a>> = file
            .parent()
            .map_or_else(Vec::new, |parent| parent.components().collect());
        shared = Some(match shared {
            None => folder,
            Some(held) => held
                .into_iter()
                .zip(folder)
                .take_while(|(one, other)| one == other)
                .map(|(one, _)| one)
                .collect(),
        });
    }
    shared.unwrap_or_default().into_iter().collect()
}

pub(crate) fn is_same_file(one: &Path, other: &Path) -> bool {
    match (fs::canonicalize(one), fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}
