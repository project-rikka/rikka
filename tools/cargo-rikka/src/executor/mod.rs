use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use prost::Message;
use tokio::sync::oneshot;

use crate::actions::Action;
use crate::protocol::reapi;
use crate::store::Store;
use crate::tree::{Blobs, Digest, File, Folder, store};

mod local;
mod remote;
mod sandbox;

pub(crate) use local::Local;
pub(crate) use remote::{LostInputs, Remote};
pub(crate) use sandbox::Sandbox;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Remembered,
    Cached,
    Executed(Duration),
}

#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) origin: Origin,
    pub(crate) exit_code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) files: BTreeMap<String, File>,
    pub(crate) folders: BTreeMap<String, Arc<Folder>>,
}

#[derive(Debug)]
pub(crate) enum Executor {
    Local(Local),
    Remote(Remote),
}

impl Executor {
    pub(crate) fn store(&self) -> &Store {
        match self {
            Self::Local(local) => local.store(),
            Self::Remote(remote) => remote.store(),
        }
    }

    pub(crate) fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    pub(crate) async fn run(&self, action: &Action) -> Result<Finished> {
        match self {
            Self::Local(local) => local.run(action).await,
            Self::Remote(remote) => remote.run(action).await,
        }
    }

    pub(crate) async fn run_pipelined(
        &self,
        interface: &Action,
        object: &Action,
        ready: oneshot::Sender<Finished>,
    ) -> Result<Finished> {
        match self {
            Self::Local(local) => local.run_pipelined(interface, object, ready).await,
            Self::Remote(_) => bail!("remote compilations are not pipelined"),
        }
    }

    pub(crate) async fn provide(&self, blobs: &Blobs) -> Result<()> {
        match self {
            Self::Local(_) => Ok(()),
            Self::Remote(remote) => remote.provide(blobs).await,
        }
    }

    pub(crate) async fn read(&self, digest: &Digest) -> Result<Vec<u8>> {
        match self {
            Self::Local(local) => local
                .store()
                .read(digest)
                .with_context(|| format!("the store lost {digest}")),
            Self::Remote(remote) => remote.kept(digest).await,
        }
    }

    pub(crate) async fn place(&self, file: &File, path: &Path) -> Result<()> {
        if let Self::Remote(remote) = self {
            remote.fetch(file).await?;
        }
        self.store().copy_out(file, path)
    }

    pub(crate) async fn download(&self, url: &str, sha256: &str) -> Result<File> {
        match self {
            Self::Local(local) => local.download(url, sha256).await,
            Self::Remote(remote) => remote.download(url, sha256).await,
        }
    }

    pub(crate) fn traffic(&self) -> Option<(u64, u64)> {
        match self {
            Self::Local(_) => None,
            Self::Remote(remote) => Some(remote.traffic()),
        }
    }
}

fn unpack(tree: &[u8]) -> Result<Folder> {
    let tree = reapi::Tree::decode(tree).context("an output folder is malformed")?;
    let mut blobs = Blobs::new();
    for child in &tree.children {
        store(child, &mut blobs);
    }
    let digest = store(&tree.root.unwrap_or_default(), &mut blobs);
    Ok(Folder { digest, blobs })
}

trait Blobbed: Sync {
    fn blob(&self, digest: &Digest) -> impl Future<Output = Result<Vec<u8>>> + Send;
}

async fn text(
    blobs: &impl Blobbed,
    inline: &Bytes,
    stored: Option<&reapi::Digest>,
) -> Result<String> {
    let bytes = match stored {
        Some(digest) if inline.is_empty() && digest.size_bytes > 0 => {
            blobs.blob(&Digest::from_message(digest)?).await?
        }
        _ => inline.to_vec(),
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn finish(
    result: reapi::ActionResult,
    origin: Origin,
    blobs: &impl Blobbed,
) -> Result<Finished> {
    let mut files = BTreeMap::new();
    for file in &result.output_files {
        let digest = file.digest.as_ref().context("an output has no digest")?;
        files.insert(
            file.path.clone(),
            File {
                digest: Digest::from_message(digest)?,
                executable: file.is_executable,
            },
        );
    }
    let mut folders = BTreeMap::new();
    for folder in &result.output_directories {
        let digest = folder
            .tree_digest
            .as_ref()
            .context("an output folder has no digest")?;
        let tree = blobs.blob(&Digest::from_message(digest)?).await?;
        folders.insert(folder.path.clone(), Arc::new(unpack(&tree)?));
    }
    let stdout = text(blobs, &result.stdout_raw, result.stdout_digest.as_ref()).await?;
    let stderr = text(blobs, &result.stderr_raw, result.stderr_digest.as_ref()).await?;
    Ok(Finished {
        origin,
        exit_code: result.exit_code,
        stdout,
        stderr,
        files,
        folders,
    })
}
