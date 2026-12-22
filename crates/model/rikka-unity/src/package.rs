use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

use flate2::read::GzDecoder;
use rikka_model_core::path::has_extension;
use rikka_model_core::{Error, ImportCtx, Limit, Result, Warning};
use rikka_sync::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, Meta, UnityMaterial};
use crate::source::TEXT_LIMIT;

const YAML_HEADER: &[u8] = b"%YAML";
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";
const HEADER_REACH: u64 = 256;
const MATERIAL_EXTENSIONS: &[&str] = &["mat"];
pub(crate) const PREFAB_EXTENSIONS: &[&str] = &["prefab"];
const KEPT_INDEXES: usize = 4;
const INDEX_LIMIT: u64 = 512 << 20;
const ENTRY_COST: u64 = 512;

static INDEXES: LazyLock<Mutex<VecDeque<Indexed>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));

struct Indexed {
    stamp: Stamp,
    index: Arc<Index>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Asset,
    Meta,
    Pathname,
}

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    file: PathBuf,
    size: u64,
    modified: SystemTime,
}

#[derive(Default)]
struct Packed {
    path: Option<String>,
    meta: Option<String>,
    text: Option<String>,
    size: u64,
    digest: u32,
}

impl Packed {
    fn is_read_as_text(&self) -> bool {
        self.path.as_deref().is_some_and(|path| {
            has_extension(path, MATERIAL_EXTENSIONS) || has_extension(path, PREFAB_EXTENSIONS)
        })
    }

    fn text_bytes(&self) -> u64 {
        [&self.path, &self.meta, &self.text]
            .into_iter()
            .flatten()
            .map(|text| text.len() as u64)
            .sum()
    }
}

#[derive(Default)]
struct Index {
    assets: FxHashMap<Guid, Packed>,
}

pub(crate) struct Package {
    file: PathBuf,
    index: Arc<Index>,
    identical: Option<Guid>,
}

impl Package {
    pub(crate) fn open(file: &Path, checkpoint: &dyn Fn() -> Result<()>) -> Result<Self> {
        let metadata = std::fs::metadata(file)?;
        let stamp = Stamp {
            file: file.to_path_buf(),
            size: metadata.len(),
            modified: metadata.modified()?,
        };
        let known = INDEXES
            .lock()
            .iter()
            .find(|indexed| indexed.stamp == stamp)
            .map(|indexed| Arc::clone(&indexed.index));
        let index = match known {
            Some(index) => index,
            None => {
                let index = Arc::new(Index::read(file, checkpoint)?);
                let mut indexes = INDEXES.lock();
                indexes.retain(|indexed| indexed.stamp.file != stamp.file);
                indexes.push_front(Indexed {
                    stamp,
                    index: Arc::clone(&index),
                });
                indexes.truncate(KEPT_INDEXES);
                index
            }
        };
        Ok(Self {
            file: file.to_path_buf(),
            index,
            identical: None,
        })
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    pub(crate) fn identical(&self) -> Option<Guid> {
        self.identical
    }

    pub(crate) fn identify(&mut self, guid: Guid) {
        self.identical = Some(guid);
    }

    pub(crate) fn identify_bytes(&mut self, model: &[u8]) {
        let digest = crc32fast::hash(model);
        self.identical = self
            .index
            .assets
            .iter()
            .find(|(_, packed)| packed.size == model.len() as u64 && packed.digest == digest)
            .map(|(guid, _)| *guid);
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = (Guid, &str)> {
        self.index
            .assets
            .iter()
            .filter_map(|(guid, packed)| Some((*guid, packed.path.as_deref()?)))
    }

    pub(crate) fn meta(&self, guid: Guid) -> Option<Meta> {
        Meta::parse(self.index.assets.get(&guid)?.meta.as_deref()?)
    }

    pub(crate) fn material(&self, guid: Guid) -> Option<UnityMaterial> {
        UnityMaterial::parse(self.index.assets.get(&guid)?.text.as_deref()?)
    }

    pub(crate) fn prefabs(&self) -> impl Iterator<Item = (Guid, &str, &str)> {
        self.index.assets.iter().filter_map(|(guid, packed)| {
            let path = packed.path.as_deref()?;
            has_extension(path, PREFAB_EXTENSIONS).then_some((*guid, path, packed.text.as_deref()?))
        })
    }

    pub(crate) fn model(&self, guid: Guid, ctx: &mut ImportCtx<'_>) -> Result<Vec<u8>> {
        let limit = ctx.options().limits.max_file_bytes;
        let mut archive = open(&self.file)?;
        for entry in archive.entries()? {
            ctx.checkpoint()?;
            let mut entry = entry?;
            if located(&entry.path()?) != Some((guid, Part::Asset)) {
                continue;
            }
            Limit::FileBytes.check(entry.size(), limit)?;
            let size = entry.size();
            return read(&mut entry, size);
        }
        Err(Error::Read {
            uri: self.name(guid),
            reason: format!("no asset {guid} in {}", self.file.display()),
        })
    }

    pub(crate) fn contents(
        &self,
        wanted: &FxHashSet<Guid>,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<FxHashMap<Guid, Arc<[u8]>>> {
        let mut found = FxHashMap::default();
        for guid in wanted.iter().filter(|guid| !self.has_asset(**guid)) {
            ctx.warn(Warning::MissingResource {
                uri: self.name(*guid),
                reason: format!("no asset {guid} in the package"),
            });
        }
        let present = wanted.iter().filter(|guid| self.has_asset(**guid)).count();
        if present == 0 {
            return Ok(found);
        }
        let allowed = ctx.options().limits.max_resource_bytes;
        let mut archive = open(&self.file)?;
        let mut visited = 0;
        for entry in archive.entries()? {
            ctx.checkpoint()?;
            let mut entry = entry?;
            let Some((guid, Part::Asset)) = located(&entry.path()?) else {
                continue;
            };
            if !wanted.contains(&guid) {
                continue;
            }
            visited += 1;
            let size = entry.size();
            match Limit::ResourceBytes.check(size, allowed) {
                Ok(()) => {
                    let bytes: Arc<[u8]> = read(&mut entry, size)?.into();
                    ctx.charge(bytes.len() as u64)?;
                    found.insert(guid, bytes);
                }
                Err(error) => ctx.warn(Warning::MissingResource {
                    uri: self.name(guid),
                    reason: error.to_string(),
                }),
            }
            if visited == present {
                break;
            }
        }
        Ok(found)
    }

    fn has_asset(&self, guid: Guid) -> bool {
        self.index
            .assets
            .get(&guid)
            .is_some_and(|packed| packed.path.is_some())
    }

    fn name(&self, guid: Guid) -> String {
        self.index
            .assets
            .get(&guid)
            .and_then(|packed| packed.path.clone())
            .unwrap_or_else(|| self.file.display().to_string())
    }
}

impl Index {
    fn read(file: &Path, checkpoint: &dyn Fn() -> Result<()>) -> Result<Self> {
        let mut index = Self::default();
        let mut archive = open(file)?;
        let mut chunk = vec![0; 64 * 1024];
        let mut held = 0;
        for entry in archive.entries()? {
            checkpoint()?;
            let mut entry = entry?;
            let Some((guid, part)) = located(&entry.path()?) else {
                continue;
            };
            let packed = index.assets.entry(guid).or_default();
            held -= packed.text_bytes();
            match part {
                Part::Pathname => {
                    packed.path = text(&mut entry)?
                        .lines()
                        .next()
                        .map(|path| path.trim().to_owned());
                }
                Part::Meta => packed.meta = Some(text(&mut entry)?),
                Part::Asset => {
                    packed.size = entry.size();
                    let mut head = Vec::new();
                    (&mut entry).take(HEADER_REACH).read_to_end(&mut head)?;
                    let mut hasher = crc32fast::Hasher::new();
                    hasher.update(&head);
                    let mut kept = (packed.size <= TEXT_LIMIT && is_yaml(&head)).then_some(head);
                    loop {
                        let count = entry.read(&mut chunk)?;
                        if count == 0 {
                            break;
                        }
                        hasher.update(&chunk[..count]);
                        if let Some(kept) = &mut kept {
                            kept.extend_from_slice(&chunk[..count]);
                        }
                    }
                    packed.digest = hasher.finalize();
                    packed.text = kept.and_then(|bytes| String::from_utf8(bytes).ok());
                }
            }
            if packed.path.is_some() && !packed.is_read_as_text() {
                packed.text = None;
            }
            held += packed.text_bytes() + ENTRY_COST;
            Limit::TotalBytes.check(held, INDEX_LIMIT)?;
        }
        for packed in index.assets.values_mut() {
            if !packed.is_read_as_text() {
                packed.text = None;
            }
        }
        Ok(index)
    }
}

fn open(file: &Path) -> io::Result<tar::Archive<GzDecoder<BufReader<File>>>> {
    Ok(tar::Archive::new(GzDecoder::new(BufReader::new(
        File::open(file)?,
    ))))
}

fn located(path: &Path) -> Option<(Guid, Part)> {
    let mut names = path
        .components()
        .rev()
        .filter_map(|component| match component {
            Component::Normal(name) => name.to_str(),
            _ => None,
        });
    let part = match names.next()? {
        "asset" => Part::Asset,
        "asset.meta" => Part::Meta,
        "pathname" => Part::Pathname,
        _ => return None,
    };
    Some((Guid::parse(names.next()?)?, part))
}

fn read(entry: &mut impl Read, size: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    entry.take(size).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn text(entry: &mut impl Read) -> Result<String> {
    let bytes = read(entry, TEXT_LIMIT)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_yaml(head: &[u8]) -> bool {
    head.strip_prefix(BYTE_ORDER_MARK)
        .unwrap_or(head)
        .starts_with(YAML_HEADER)
}
