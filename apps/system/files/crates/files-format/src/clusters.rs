use crate::units::{GIB, KIB, MIB, TIB};

const FAT32_RESERVED_SECTORS: u64 = 32;
const FAT32_ENTRY_BYTES: u64 = 8;
const FAT32_FEWEST: u64 = 65_525;
const FAT32_MOST: u64 = 0x0FFF_FFF5;
const EXFAT_MOST: u64 = 0xFFFF_FFF5;
const NTFS_MOST: u64 = u32::MAX as u64;
const FEWEST_CLUSTERS: u64 = 64;

pub(crate) fn fat32(size: u64, sector: u32) -> Vec<u32> {
    powers(512, 64 * KIB)
        .filter(|cluster| *cluster >= sector)
        .filter(|cluster| {
            let count = size.saturating_sub(FAT32_RESERVED_SECTORS * u64::from(sector))
                / (u64::from(*cluster) + FAT32_ENTRY_BYTES);
            (FAT32_FEWEST..=FAT32_MOST).contains(&count)
        })
        .collect()
}

pub(crate) fn exfat(size: u64, sector: u32) -> Vec<u32> {
    counted(size, sector, 512, 32 * MIB, EXFAT_MOST)
}

pub(crate) fn ntfs(size: u64, sector: u32) -> Vec<u32> {
    counted(size, sector, 512, 64 * KIB, NTFS_MOST)
}

pub(crate) fn blocks(sector: u32) -> Vec<u32> {
    [1024, 2048, 4096]
        .into_iter()
        .filter(|block| *block >= sector)
        .collect()
}

pub(crate) fn fat32_default(size: u64) -> u32 {
    let bytes = match size {
        size if size < 64 * MIB => 512,
        size if size < 128 * MIB => KIB,
        size if size < 256 * MIB => 2 * KIB,
        size if size < 8 * GIB => 4 * KIB,
        size if size < 16 * GIB => 8 * KIB,
        size if size < 32 * GIB => 16 * KIB,
        _ => 32 * KIB,
    };
    narrow(bytes)
}

pub(crate) fn exfat_default(size: u64) -> u32 {
    let bytes = match size {
        size if size <= 256 * MIB => 4 * KIB,
        size if size <= 32 * GIB => 32 * KIB,
        _ => 128 * KIB,
    };
    narrow(bytes)
}

pub(crate) fn ntfs_default(size: u64) -> u32 {
    let bytes = match size {
        size if size <= 16 * TIB => 4 * KIB,
        size if size <= 32 * TIB => 8 * KIB,
        size if size <= 64 * TIB => 16 * KIB,
        size if size <= 128 * TIB => 32 * KIB,
        _ => 64 * KIB,
    };
    narrow(bytes)
}

pub(crate) fn nearest(wanted: u32, allowed: &[u32]) -> Option<u32> {
    allowed
        .iter()
        .copied()
        .find(|cluster| *cluster >= wanted)
        .or_else(|| allowed.last().copied())
}

fn counted(size: u64, sector: u32, smallest: u64, largest: u64, most: u64) -> Vec<u32> {
    powers(smallest, largest)
        .filter(|cluster| *cluster >= sector)
        .filter(|cluster| {
            let cluster = u64::from(*cluster);
            size / cluster <= most && cluster * FEWEST_CLUSTERS <= size
        })
        .collect()
}

fn powers(smallest: u64, largest: u64) -> impl Iterator<Item = u32> {
    std::iter::successors(Some(smallest), |size| Some(size * 2))
        .take_while(move |size| *size <= largest)
        .map(narrow)
}

fn narrow(bytes: u64) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}
