use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use prost::Message;

use crate::protocol::reapi;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Digest {
    hash: [u8; 32],
    pub(crate) size: u64,
}

impl Digest {
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self {
            hash: *blake3::hash(bytes).as_bytes(),
            size: bytes.len() as u64,
        }
    }

    pub(crate) fn hash(&self) -> String {
        blake3::Hash::from_bytes(self.hash).to_hex().to_string()
    }

    pub(crate) fn to_message(self) -> reapi::Digest {
        reapi::Digest {
            hash: self.hash(),
            size_bytes: self.size as i64,
        }
    }

    pub(crate) fn from_message(message: &reapi::Digest) -> Result<Self> {
        let hash = blake3::Hash::from_hex(&message.hash)
            .with_context(|| format!("`{}` is not a BLAKE3 hash", message.hash))?;
        Ok(Self {
            hash: *hash.as_bytes(),
            size: u64::try_from(message.size_bytes).context("a digest has a negative size")?,
        })
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.hash(), self.size)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Source {
    Bytes(Bytes),
    File(PathBuf),
}

pub(crate) type Blobs = HashMap<Digest, Source>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) digest: Digest,
    pub(crate) executable: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    entries: BTreeMap<String, Entry>,
}

#[derive(Clone, Debug)]
enum Entry {
    File(File),
    Sealed(Digest),
    Tree(Tree),
}

impl Tree {
    pub(crate) fn insert_file(&mut self, path: &str, file: File) -> Result<()> {
        self.insert(path, Entry::File(file))
    }

    pub(crate) fn insert_folder(&mut self, path: &str, folder: Digest) -> Result<()> {
        self.insert(path, Entry::Sealed(folder))
    }

    fn insert(&mut self, path: &str, entry: Entry) -> Result<()> {
        let Some((folder, rest)) = path.split_once('/') else {
            self.entries.insert(path.to_owned(), entry);
            return Ok(());
        };
        let inside = self
            .entries
            .entry(folder.to_owned())
            .or_insert_with(|| Entry::Tree(Tree::default()));
        match inside {
            Entry::Tree(tree) => tree.insert(rest, entry),
            Entry::File(_) | Entry::Sealed(_) => {
                bail!("input {path} lies inside another input, {folder}")
            }
        }
    }

    fn absorb(&mut self, folder: &Folder, digest: &Digest) -> Result<()> {
        let Some(Source::Bytes(bytes)) = folder.blobs.get(digest) else {
            bail!("an output folder lacks its listing {digest}");
        };
        let directory = reapi::Directory::decode(bytes.clone())?;
        for file in &directory.files {
            let digest = file.digest.as_ref().context("a file has no digest")?;
            self.insert_file(
                &file.name,
                File {
                    digest: Digest::from_message(digest)?,
                    executable: file.is_executable,
                },
            )?;
        }
        for inner in &directory.directories {
            let digest = inner.digest.as_ref().context("a folder has no digest")?;
            let entry = self
                .entries
                .entry(inner.name.clone())
                .or_insert_with(|| Entry::Tree(Self::default()));
            let Entry::Tree(tree) = entry else {
                bail!("output {} is both a file and a folder", inner.name);
            };
            tree.absorb(folder, &Digest::from_message(digest)?)?;
        }
        Ok(())
    }

    pub(crate) fn seal(&self, blobs: &mut Blobs) -> Digest {
        let mut directory = reapi::Directory::default();
        for (name, entry) in &self.entries {
            match entry {
                Entry::File(file) => directory.files.push(reapi::FileNode {
                    name: name.clone(),
                    digest: Some(file.digest.to_message()),
                    is_executable: file.executable,
                    node_properties: None,
                }),
                Entry::Sealed(digest) => directory.directories.push(reapi::DirectoryNode {
                    name: name.clone(),
                    digest: Some(digest.to_message()),
                }),
                Entry::Tree(tree) => directory.directories.push(reapi::DirectoryNode {
                    name: name.clone(),
                    digest: Some(tree.seal(blobs).to_message()),
                }),
            }
        }
        store(&directory, blobs)
    }
}

pub(crate) fn store(message: &impl Message, blobs: &mut Blobs) -> Digest {
    let bytes = Bytes::from(message.encode_to_vec());
    let digest = Digest::of(&bytes);
    blobs.insert(digest, Source::Bytes(bytes));
    digest
}

#[derive(Debug)]
pub(crate) struct Folder {
    pub(crate) digest: Digest,
    pub(crate) blobs: Blobs,
}

impl Folder {
    pub(crate) fn merge(folders: &[Arc<Self>]) -> Result<Self> {
        let mut merged = Tree::default();
        for folder in folders {
            merged.absorb(folder, &folder.digest)?;
        }
        let mut blobs = Blobs::new();
        let digest = merged.seal(&mut blobs);
        Ok(Self { digest, blobs })
    }

    pub(crate) fn read(root: &Path, skipped: impl Fn(&Path) -> bool) -> Result<Self> {
        let mut blobs = Blobs::new();
        let tree = read_tree(root, &skipped, &mut blobs)?;
        let digest = tree.seal(&mut blobs);
        Ok(Self { digest, blobs })
    }
}

fn read_tree(folder: &Path, skipped: &impl Fn(&Path) -> bool, blobs: &mut Blobs) -> Result<Tree> {
    let mut tree = Tree::default();
    let listing = std::fs::read_dir(folder)
        .with_context(|| format!("failed to read {}", folder.display()))?;
    for entry in listing {
        let entry = entry.with_context(|| format!("failed to read {}", folder.display()))?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|name| anyhow::anyhow!("{} is not UTF-8", Path::new(&name).display()))?;
        let metadata = std::fs::metadata(&path)
            .with_context(|| format!("failed to inspect {}", path.display()))?;
        if metadata.is_dir() {
            if !skipped(&path) {
                let inner = read_tree(&path, skipped, blobs)?;
                if !inner.entries.is_empty() {
                    tree.entries.insert(name, Entry::Tree(inner));
                }
            }
        } else if metadata.is_file() {
            tree.entries
                .insert(name, Entry::File(read_file(&path, &metadata, blobs)?));
        }
    }
    Ok(tree)
}

pub(crate) fn read_file(
    path: &Path,
    metadata: &std::fs::Metadata,
    blobs: &mut Blobs,
) -> Result<File> {
    use std::os::unix::fs::PermissionsExt;

    let bytes =
        std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let digest = Digest::of(&bytes);
    blobs.insert(digest, Source::File(path.to_owned()));
    Ok(File {
        digest,
        executable: metadata.permissions().mode() & 0o111 != 0,
    })
}
