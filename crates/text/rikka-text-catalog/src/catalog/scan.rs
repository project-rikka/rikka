use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::Path;

use rikka_parallel::Parallel;
use rikka_text_font::FontFile;

use crate::coverage::{CoverageBuilder, Page};
use crate::discovery::{FileStamp, FontData, sealed};
use crate::face::{FaceRecord, extract};

const SCAN: Parallel = Parallel::new("rikka-font-scan");

pub(crate) type ScannedFace = (FaceRecord, Vec<(u16, Page)>);

pub(crate) struct ScannedFile {
    pub(crate) stamp: FileStamp,
    pub(crate) faces: Vec<ScannedFace>,
}

pub(crate) fn scan_files(paths: &[&Path]) -> Vec<io::Result<ScannedFile>> {
    let mut order: Vec<usize> = (0..paths.len()).collect();
    order.sort_by_cached_key(|&index| {
        Reverse(fs::metadata(paths[index]).map_or(0, |metadata| metadata.len()))
    });
    let scanned = SCAN.map_with(
        order.iter().copied(),
        CoverageBuilder::new,
        |coverage, index| {
            let path = paths[index];
            let (data, stamp) = FontData::open_description(path)?;
            Ok(ScannedFile {
                stamp,
                faces: scan_faces(data.bytes(), &stem(path), coverage),
            })
        },
    );
    let mut files: Vec<Option<io::Result<ScannedFile>>> = paths.iter().map(|_| None).collect();
    for (index, file) in order.into_iter().zip(scanned) {
        files[index] = Some(file);
    }
    files.into_iter().flatten().collect()
}

pub(crate) fn sealed_files(paths: &[&Path]) -> Vec<bool> {
    SCAN.map(paths, |path| sealed(path))
}

pub(crate) fn scan_bytes(sources: &[(&[u8], String)]) -> Vec<Vec<ScannedFace>> {
    SCAN.map_with(sources, CoverageBuilder::new, |coverage, (bytes, stem)| {
        scan_faces(bytes, stem, coverage)
    })
}

fn scan_faces(bytes: &[u8], stem: &str, coverage: &mut CoverageBuilder) -> Vec<ScannedFace> {
    let Ok(file) = FontFile::new(bytes) else {
        return Vec::new();
    };
    file.faces()
        .filter_map(Result::ok)
        .map(|font| extract(&font, stem, coverage))
        .collect()
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}
