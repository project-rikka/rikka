use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use files_core::{Location, Sorting};
use files_vfs::{Backend, ListOptions, LocalBackend};
use rikka_mime::Database;

const FILES: usize = 10_000;
const LARGE_FILES: usize = 1_000;
const LARGE_BYTES: usize = 32 * 1024;
const ROUNDS: usize = 5;

const ELF_HEAD: &[u8] = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0\x01\0\0\0";

fn main() {
    let roots: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if roots.is_empty() {
        eprintln!("usage: listing <folder>...");
        std::process::exit(2);
    }
    let backend = LocalBackend::new(Arc::new(Database::load()));
    println!(
        "| folder | {FILES} files without extension | {FILES} named files | sorting {FILES} names | {LARGE_FILES} programs without extension | {LARGE_FILES} unknown files without extension |"
    );
    println!("|---|---|---|---|---|---|");
    for root in &roots {
        let scratch = tempfile::Builder::new()
            .prefix("rikka-listing-")
            .tempdir_in(root)
            .expect("a scratch folder");
        let line = |index: usize| format!("line {index}\nsome words to sniff\n").into_bytes();
        let nameless = folder(scratch.path(), "nameless", "", FILES, line);
        let named = folder(scratch.path(), "named", ".txt", FILES, line);
        let programs = folder(scratch.path(), "programs", "", LARGE_FILES, |index| {
            noise(index, ELF_HEAD)
        });
        let unknown = folder(scratch.path(), "unknown", "", LARGE_FILES, |index| {
            noise(index, b"\0")
        });
        println!(
            "| {} | {:.1} ms | {:.1} ms | {:.2} ms | {:.1} ms | {:.1} ms |",
            root.display(),
            listing(&backend, &nameless, FILES).as_secs_f64() * 1000.0,
            listing(&backend, &named, FILES).as_secs_f64() * 1000.0,
            sorting(&backend, &named).as_secs_f64() * 1000.0,
            listing(&backend, &programs, LARGE_FILES).as_secs_f64() * 1000.0,
            listing(&backend, &unknown, LARGE_FILES).as_secs_f64() * 1000.0
        );
    }
}

fn noise(index: usize, head: &[u8]) -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ index as u64;
    let mut bytes = head.to_vec();
    while bytes.len() < LARGE_BYTES {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes
}

fn folder(
    scratch: &Path,
    name: &str,
    extension: &str,
    files: usize,
    contents: impl Fn(usize) -> Vec<u8>,
) -> PathBuf {
    let folder = scratch.join(name);
    std::fs::create_dir(&folder).expect("a folder");
    for index in 0..files {
        std::fs::write(
            folder.join(format!("file-{index:05}{extension}")),
            contents(index),
        )
        .expect("a file");
    }
    folder
}

fn sorting(backend: &LocalBackend, folder: &Path) -> Duration {
    let listed = backend
        .list(&Location::from_path(folder), ListOptions::default())
        .expect("the folder listed");
    let mut times: Vec<Duration> = (0..=ROUNDS)
        .map(|_| {
            let mut entries = listed.clone();
            let started = Instant::now();
            Sorting::new().apply(&mut entries);
            started.elapsed()
        })
        .skip(1)
        .collect();
    times.sort();
    times[times.len() / 2]
}

fn listing(backend: &LocalBackend, folder: &Path, files: usize) -> Duration {
    let at = Location::from_path(folder);
    let mut times: Vec<Duration> = (0..=ROUNDS)
        .map(|_| {
            let started = Instant::now();
            let entries = backend
                .list(&at, ListOptions::default())
                .expect("the folder listed");
            assert_eq!(entries.len(), files);
            started.elapsed()
        })
        .skip(1)
        .collect();
    times.sort();
    times[times.len() / 2]
}
