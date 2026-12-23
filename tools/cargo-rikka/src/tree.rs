use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use bytes::Bytes;
use prost::Message;
use sha2::{Digest as _, Sha256};

use crate::protocol::reapi;

const READ_CHUNK: usize = 1 << 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Digest {
    hash: [u8; 32],
    pub(crate) size: u64,
}

impl Digest {
    pub(crate) const BYTES: usize = 40;

    pub(crate) fn to_bytes(self) -> [u8; Self::BYTES] {
        let mut bytes = [0; Self::BYTES];
        bytes[..32].copy_from_slice(&self.hash);
        bytes[32..].copy_from_slice(&self.size.to_le_bytes());
        bytes
    }

    pub(crate) fn from_bytes(bytes: &[u8; Self::BYTES]) -> Self {
        let (hash, size) = bytes.split_at(32);
        Self {
            hash: hash.try_into().expect("the first part is the hash"),
            size: u64::from_le_bytes(size.try_into().expect("the last part is the size")),
        }
    }

    pub(crate) fn of_file(path: &Path) -> Result<Self> {
        std::fs::File::open(path)
            .map_err(anyhow::Error::from)
            .and_then(|mut file| Self::of_reader(&mut file))
            .with_context(|| format!("failed to read {}", path.display()))
    }

    pub(crate) fn of_reader(source: &mut impl Read) -> Result<Self> {
        let mut hasher = Sha256::new();
        let mut chunk = vec![0; READ_CHUNK];
        let mut size = 0;
        loop {
            let read = source.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            hasher.update(&chunk[..read]);
            size += read as u64;
        }
        Ok(Self {
            hash: hasher.finalize().into(),
            size,
        })
    }

    pub fn of(bytes: &[u8]) -> Self {
        Self {
            hash: Sha256::digest(bytes).into(),
            size: bytes.len() as u64,
        }
    }

    pub(crate) fn sri(&self) -> String {
        format!("sha256-{}", BASE64_STANDARD.encode(self.hash))
    }

    pub(crate) fn parse(hash: &str, size: u64) -> Option<Self> {
        let digits = hash.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let mut parsed = [0; 32];
        for (byte, pair) in parsed.iter_mut().zip(digits.chunks(2)) {
            let digit = |digit: u8| char::from(digit).to_digit(16);
            *byte = (digit(pair[0])? << 4 | digit(pair[1])?) as u8;
        }
        Some(Self { hash: parsed, size })
    }

    pub(crate) fn hash(&self) -> String {
        let mut text = String::with_capacity(64);
        for byte in self.hash {
            text.push(char::from_digit(u32::from(byte >> 4), 16).expect("half a byte is a digit"));
            text.push(char::from_digit(u32::from(byte & 15), 16).expect("half a byte is a digit"));
        }
        text
    }

    pub(crate) fn to_message(self) -> reapi::Digest {
        reapi::Digest {
            hash: self.hash(),
            size_bytes: self.size as i64,
        }
    }

    pub(crate) fn from_message(message: &reapi::Digest) -> Result<Self> {
        let size = u64::try_from(message.size_bytes).context("a digest has a negative size")?;
        Self::parse(&message.hash, size)
            .with_context(|| format!("`{}` is not a SHA-256 hash", message.hash))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct File {
    pub digest: Digest,
    pub executable: bool,
}

impl File {
    pub fn plain(digest: Digest) -> Self {
        Self {
            digest,
            executable: false,
        }
    }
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

    pub(crate) fn insert_tree(&mut self, name: String, tree: Self) {
        if !tree.entries.is_empty() {
            self.entries.insert(name, Entry::Tree(tree));
        }
    }

    pub(crate) fn insert_folder(&mut self, path: &str, folder: Digest) -> Result<()> {
        self.insert(path, Entry::Sealed(folder))
    }

    pub(crate) fn visit(
        &self,
        messages: &impl Fn(&Digest) -> Option<Source>,
        visitor: &mut impl Visitor,
    ) -> Result<()> {
        for (name, entry) in &self.entries {
            match entry {
                Entry::File(file) => visitor.file(name, file)?,
                Entry::Sealed(digest) => {
                    visitor.enter(name)?;
                    visit_folder(digest, messages, visitor)?;
                    visitor.leave();
                }
                Entry::Tree(tree) => {
                    visitor.enter(name)?;
                    tree.visit(messages, visitor)?;
                    visitor.leave();
                }
            }
        }
        Ok(())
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

pub(crate) trait Visitor {
    fn enter(&mut self, folder: &str) -> Result<()>;
    fn leave(&mut self);
    fn file(&mut self, name: &str, file: &File) -> Result<()>;
}

pub(crate) fn visit_folder(
    folder: &Digest,
    messages: &impl Fn(&Digest) -> Option<Source>,
    visitor: &mut impl Visitor,
) -> Result<()> {
    let Some(Source::Bytes(bytes)) = messages(folder) else {
        bail!("an input folder lacks its listing {folder}");
    };
    let directory = reapi::Directory::decode(bytes)?;
    for file in &directory.files {
        let digest = file.digest.as_ref().context("a file has no digest")?;
        visitor.file(
            &file.name,
            &File {
                digest: Digest::from_message(digest)?,
                executable: file.is_executable,
            },
        )?;
    }
    for inner in &directory.directories {
        let digest = inner.digest.as_ref().context("a folder has no digest")?;
        visitor.enter(&inner.name)?;
        visit_folder(&Digest::from_message(digest)?, messages, visitor)?;
        visitor.leave();
    }
    Ok(())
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
}
