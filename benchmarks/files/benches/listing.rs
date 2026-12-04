use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use files_core::Location;
use files_vfs::{Backend, ListOptions, LocalBackend};
use rikka_mime::Database;

const FILES: usize = 10_000;
const ROUNDS: usize = 5;

fn main() {
    let roots: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if roots.is_empty() {
        eprintln!("usage: listing <folder>...");
        std::process::exit(2);
    }
    let backend = LocalBackend::new(Arc::new(Database::load()));
    println!("| folder | {FILES} files without extension | {FILES} named files |");
    println!("|---|---|---|");
    for root in &roots {
        let scratch = tempfile::Builder::new()
            .prefix("rikka-listing-")
            .tempdir_in(root)
            .expect("a scratch folder");
        let nameless = folder(scratch.path(), "nameless", "");
        let named = folder(scratch.path(), "named", ".txt");
        println!(
            "| {} | {:.1} ms | {:.1} ms |",
            root.display(),
            listing(&backend, &nameless).as_secs_f64() * 1000.0,
            listing(&backend, &named).as_secs_f64() * 1000.0
        );
    }
}

fn folder(scratch: &Path, name: &str, extension: &str) -> PathBuf {
    let folder = scratch.join(name);
    std::fs::create_dir(&folder).expect("a folder");
    for index in 0..FILES {
        std::fs::write(
            folder.join(format!("file-{index:05}{extension}")),
            format!("line {index}\nsome words to sniff\n"),
        )
        .expect("a file");
    }
    folder
}

fn listing(backend: &LocalBackend, folder: &Path) -> Duration {
    let at = Location::from_path(folder);
    let mut times: Vec<Duration> = (0..=ROUNDS)
        .map(|_| {
            let started = Instant::now();
            let entries = backend
                .list(&at, ListOptions::default())
                .expect("the folder listed");
            assert_eq!(entries.len(), FILES);
            started.elapsed()
        })
        .skip(1)
        .collect();
    times.sort();
    times[times.len() / 2]
}
