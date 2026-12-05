use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use rikka_net::{CancelToken, Checksum, Client, Flow, Progress};
use sha2::{Digest, Sha256};
use windows_files::Lock;

use crate::dependency::Download;
use crate::error::{Error, Result, io};

const DEPENDENCIES: &str = "windows/dependencies";

const HASH_BUFFER: usize = 1 << 20;

#[derive(Clone, Debug)]
pub struct DownloadCache {
    root: PathBuf,
    client: Client,
}

impl DownloadCache {
    pub fn open() -> Result<DownloadCache> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(DownloadCache::new(paths.cache_dir().join(DEPENDENCIES)))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> DownloadCache {
        DownloadCache {
            root: root.into(),
            client: Client::new(),
        }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn path_of(&self, download: &Download) -> PathBuf {
        self.root
            .join(format!("{}-{}", download.sha256, download.file_name))
    }

    pub fn cached(&self, download: &Download) -> Result<Option<PathBuf>> {
        let path = self.path_of(download);
        let _lock = self.lock(download)?;
        Ok(verified(&path, download)?.then_some(path))
    }

    pub fn fetch(
        &self,
        download: &Download,
        cancel: &CancelToken,
        mut progress: impl FnMut(Progress) + Send + 'static,
    ) -> Result<PathBuf> {
        let path = self.path_of(download);
        let _lock = self.lock(download)?;
        if verified(&path, download)? {
            return Ok(path);
        }
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(io("remove", &path)(error));
            }
            _ => {}
        }
        let checksum = Checksum::sha256(download.sha256).map_err(fetch_error(download))?;
        self.client
            .download(download.url, &path)
            .resume(true)
            .checksum(checksum)
            .cancel_token(cancel.clone())
            .on_progress(move |update| {
                progress(update);
                Flow::Continue
            })
            .spawn()
            .join()
            .map_err(fetch_error(download))?;
        let size = fs::metadata(&path).map_err(io("inspect", &path))?.len();
        if size != download.size {
            return Err(Error::UnexpectedSize {
                url: download.url,
                expected: download.size,
                actual: size,
            });
        }
        Ok(path)
    }

    fn lock(&self, download: &Download) -> Result<Lock> {
        fs::create_dir_all(&self.root).map_err(io("create", &self.root))?;
        Ok(Lock::keyed(&self.root, download.sha256)?)
    }
}

fn fetch_error(download: &Download) -> impl FnOnce(rikka_net::Error) -> Error + '_ {
    move |source| {
        if source.is_cancelled() {
            Error::Cancelled
        } else {
            Error::Fetch {
                url: download.url,
                source,
            }
        }
    }
}

fn verified(path: &Path, download: &Download) -> Result<bool> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io("open", path)(error)),
    };
    let size = file.metadata().map_err(io("inspect", path))?.len();
    if size != download.size {
        return Ok(false);
    }
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; HASH_BUFFER];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(io("read", path)(error)),
        };
        hasher.update(&buffer[..read]);
    }
    Ok(rikka_types::hex::encode(hasher.finalize()) == download.sha256)
}
