use std::io::ErrorKind;
use std::path::Path;

use rikka_file_format::{Error, JsonFormat};
use serde::Serialize;
use serde::de::DeserializeOwned;

const UNREADABLE_EXTENSION: &str = "unreadable.json";

#[must_use]
pub fn load<T: DeserializeOwned + Default>(
    format: JsonFormat,
    folder: &Path,
    file: &str,
    what: &str,
) -> T {
    let path = folder.join(file);
    match format.load(&path) {
        Ok(document) => document,
        Err(Error::Read { source, .. }) if source.kind() == ErrorKind::NotFound => T::default(),
        Err(error) => {
            let aside = path.with_extension(UNREADABLE_EXTENSION);
            tracing::warn!(
                "failed to read {what}, keeping it as {}: {error}",
                aside.display()
            );
            if let Err(error) = std::fs::rename(&path, &aside) {
                tracing::warn!("failed to keep the unreadable {what}: {error}");
            }
            T::default()
        }
    }
}

pub fn save<T: Serialize + ?Sized>(format: JsonFormat, file: &Path, document: &T, what: &str) {
    if let Some(folder) = file.parent()
        && let Err(error) = std::fs::create_dir_all(folder)
    {
        tracing::warn!("failed to make the folder of {what}: {error}");
        return;
    }
    if let Err(error) = format.save(file, document) {
        tracing::warn!("failed to save {what}: {error}");
    }
}
