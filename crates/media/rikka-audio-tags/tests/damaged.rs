use std::path::{Path, PathBuf};

use rikka_audio_decode::WavDepth;
use rikka_audio_tags::read;
use rikka_test_property::Property;

use crate::support::{self, Sample};

const FILES: [fn(&Path) -> PathBuf; 7] = [
    |dir| support::wav(dir, "a.wav", 8_000, WavDepth::Pcm16, 0.1),
    |dir| support::flac(dir, "b.flac", 96_000, 24, 192_000),
    |dir| support::mp3(dir, "c.mp3", 10),
    |dir| support::opus(dir, "d.opus", 3),
    |dir| support::mp4(dir, "e.m4a", Sample::Aac),
    |dir| {
        support::dsf(
            dir,
            "f.dsf",
            2_822_400,
            4096 * 8,
            b"ID3\x04\0\0\0\0\0\x0aTIT2\0\0",
        )
    },
    |dir| support::dff(dir, "g.dff", 2_822_400, 4096, &[]),
];

#[test]
fn damaged_files_never_panic() {
    let folder = support::folder();
    let originals: Vec<(PathBuf, Vec<u8>)> = FILES
        .iter()
        .map(|make| {
            let path = make(folder.path());
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    Property::new().cases(1024).check(
        |source| {
            let which = source.below(originals.len());
            (which, source.damage(&originals[which].1))
        },
        |(which, damaged)| {
            let path = &originals[which].0;
            std::fs::write(path, &damaged.0).unwrap();
            let _ = read(path);
        },
    );
}
