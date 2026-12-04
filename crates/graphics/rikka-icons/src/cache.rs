use std::path::Path;

use crate::bytes::Bytes;
use crate::directory::Directory;
use crate::theme::Extension;

pub(crate) const FILE_NAME: &str = "icon-theme.cache";

const MAJOR_VERSION: u16 = 1;
const HASH_OFFSET: usize = 4;
const DIRECTORY_LIST_OFFSET: usize = 8;
const END_OF_CHAIN: u32 = u32::MAX;
const CHAIN_LINK: usize = 12;
const IMAGE: usize = 8;
const HAS_SUFFIX_SVG: u16 = 1 << 1;
const HAS_SUFFIX_PNG: u16 = 1 << 2;

pub(crate) struct IconCache {
    bytes: Bytes,
    hash: usize,
    buckets: u32,
    directories: Box<[Option<u32>]>,
}

impl IconCache {
    pub(crate) fn open(path: &Path, directories: &[Directory]) -> Option<IconCache> {
        let bytes = Bytes::read(path)
            .inspect_err(|error| tracing::debug!("cannot read {}: {error}", path.display()))
            .ok()?;
        let data = bytes.as_slice();
        if read_u16(data, 0)? != MAJOR_VERSION {
            tracing::debug!("{} has an unknown version", path.display());
            return None;
        }
        let hash = read_u32(data, HASH_OFFSET)? as usize;
        let buckets = read_u32(data, hash)?;
        if buckets == 0 || data.len() < hash + 4 + 4 * buckets as usize {
            return None;
        }
        let list = read_u32(data, DIRECTORY_LIST_OFFSET)? as usize;
        let listed = read_u32(data, list)? as usize;
        let directories = (0..listed)
            .map(|at| {
                let name = read_str(data, read_u32(data, list + 4 + 4 * at)? as usize)?;
                Some(
                    directories
                        .iter()
                        .position(|directory| directory.path == name)
                        .map(|position| position as u32),
                )
            })
            .collect::<Option<Box<[Option<u32>]>>>()?;
        Some(IconCache {
            bytes,
            hash,
            buckets,
            directories,
        })
    }

    pub(crate) fn images(&self, name: &str, mut found: impl FnMut(u32, Extension)) {
        let data = self.bytes.as_slice();
        let bucket = (name_hash(name) % self.buckets) as usize;
        let Some(mut link) = read_u32(data, self.hash + 4 + 4 * bucket) else {
            return;
        };
        for _ in 0..data.len() / CHAIN_LINK {
            if link == END_OF_CHAIN {
                return;
            }
            let link_at = link as usize;
            let Some(named) = read_u32(data, link_at + 4) else {
                return;
            };
            if read_str(data, named as usize) == Some(name) {
                self.list_images(data, link_at, &mut found);
                return;
            }
            let Some(next) = read_u32(data, link_at) else {
                return;
            };
            link = next;
        }
    }

    fn list_images(&self, data: &[u8], link_at: usize, found: &mut impl FnMut(u32, Extension)) {
        let Some(list) = read_u32(data, link_at + 8).map(|list| list as usize) else {
            return;
        };
        let Some(images) = read_u32(data, list) else {
            return;
        };
        for at in 0..images as usize {
            let image = list + 4 + IMAGE * at;
            let (Some(directory), Some(flags)) = (read_u16(data, image), read_u16(data, image + 2))
            else {
                return;
            };
            let Some(&Some(directory)) = self.directories.get(usize::from(directory)) else {
                continue;
            };
            if flags & HAS_SUFFIX_SVG != 0 {
                found(directory, Extension::Svg);
            }
            if flags & HAS_SUFFIX_PNG != 0 {
                found(directory, Extension::Png);
            }
        }
    }
}

fn name_hash(name: &str) -> u32 {
    let mut bytes = name.bytes().map(|byte| byte as i8 as u32);
    let Some(first) = bytes.next() else {
        return 0;
    };
    bytes.fold(first, |hash, byte| {
        (hash << 5).wrapping_sub(hash).wrapping_add(byte)
    })
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn read_str(data: &[u8], at: usize) -> Option<&str> {
    let tail = data.get(at..)?;
    let end = tail.iter().position(|&byte| byte == 0)?;
    std::str::from_utf8(&tail[..end]).ok()
}
