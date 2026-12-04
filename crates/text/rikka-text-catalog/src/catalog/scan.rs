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
    let loaded = SCAN.map(paths, |path| FontData::open(path));
    let sources: Vec<(&[u8], String)> = loaded
        .iter()
        .zip(paths)
        .map(|(data, path)| {
            let bytes = data.as_ref().map_or(&[][..], |(data, _)| data.bytes());
            (bytes, stem(path))
        })
        .collect();
    let scanned = scan_bytes(&sources);
    loaded
        .into_iter()
        .zip(scanned)
        .map(|(data, faces)| {
            let (_, stamp) = data?;
            Ok(ScannedFile { stamp, faces })
        })
        .collect()
}

pub(crate) fn sealed_files(paths: &[&Path]) -> Vec<bool> {
    SCAN.map(paths, |path| sealed(path))
}

pub(crate) fn scan_bytes(sources: &[(&[u8], String)]) -> Vec<Vec<ScannedFace>> {
    let mut jobs: Vec<(usize, u32)> = Vec::new();
    for (file, (bytes, _)) in sources.iter().enumerate() {
        if let Ok(font_file) = FontFile::new(bytes) {
            jobs.extend((0..font_file.face_count()).map(|face| (file, face)));
        }
    }
    jobs.sort_by_key(|&(file, _)| std::cmp::Reverse(sources[file].0.len()));
    let faces = SCAN.map_with(&jobs, CoverageBuilder::new, |coverage, &(file, face)| {
        let (bytes, stem) = &sources[file];
        let font = FontFile::new(bytes).ok()?.face(face).ok()?;
        Some(extract(&font, stem, coverage))
    });
    let mut grouped: Vec<Vec<(u32, ScannedFace)>> = sources.iter().map(|_| Vec::new()).collect();
    for (&(file, index), face) in jobs.iter().zip(faces) {
        if let Some(face) = face {
            grouped[file].push((index, face));
        }
    }
    grouped
        .into_iter()
        .map(|mut faces| {
            faces.sort_by_key(|&(index, _)| index);
            faces.into_iter().map(|(_, face)| face).collect()
        })
        .collect()
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}
