use std::io;
use std::path::{Path, PathBuf};

use rikka_format::{numbered_names, safe_file_name};
use rikka_proton_api::offload;
use tokio::fs::{File, OpenOptions};
use tokio::io::AsyncWriteExt as _;

const PARTIAL_PREFIX: &str = ".rikka-drive-";
const PARTIAL_SUFFIX: &str = ".part";
const PARTIAL_TOKEN_LEN: usize = 8;
const FALLBACK_NAME: &str = "file";

pub(crate) struct PartialFile {
    file: File,
    path: PathBuf,
    folder: PathBuf,
    placed: bool,
}

impl PartialFile {
    pub(crate) async fn create(folder: &Path) -> io::Result<PartialFile> {
        let token = rikka_proton_pgp::random_hex(PARTIAL_TOKEN_LEN);
        let path = folder.join(format!("{PARTIAL_PREFIX}{token}{PARTIAL_SUFFIX}"));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await?;

        Ok(PartialFile {
            file,
            path,
            folder: folder.to_owned(),
            placed: false,
        })
    }

    pub(crate) async fn write(&mut self, block: &[u8]) -> io::Result<()> {
        self.file.write_all(block).await
    }

    pub(crate) async fn place(mut self, name: &str) -> io::Result<PathBuf> {
        self.file.flush().await?;
        self.file.sync_all().await?;

        let name = safe_file_name(name).unwrap_or_else(|| FALLBACK_NAME.to_owned());
        let (from, folder) = (self.path.clone(), self.folder.clone());
        let placed = offload(move || move_to_free_name(&from, &folder, &name)).await?;
        self.placed = true;
        Ok(placed)
    }
}

impl Drop for PartialFile {
    fn drop(&mut self) {
        if !self.placed {
            std::fs::remove_file(&self.path).ok();
        }
    }
}

fn move_to_free_name(from: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    for candidate in numbered_names(name) {
        let target = folder.join(candidate);
        match rikka_fs::rename_new(from, &target) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}
