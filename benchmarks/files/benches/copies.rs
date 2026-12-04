use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_file_operations::{Local, Task};

const LARGE_BYTES: usize = 1 << 30;
const BLOCK_BYTES: usize = 1 << 20;
const SMALL_FILES: usize = 10_000;
const SMALL_BYTES: usize = 16 * 1024;
const ROUNDS: usize = 3;

fn main() {
    let roots: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if roots.is_empty() {
        eprintln!("usage: copies <folder>...");
        std::process::exit(2);
    }
    println!("| folder | copied | 1 GiB file | {SMALL_FILES} small files |");
    println!("|---|---|---|---|");
    for root in &roots {
        let scratch = tempfile::Builder::new()
            .prefix("rikka-copies-")
            .tempdir_in(root)
            .expect("a scratch folder");
        let large = scratch.path().join("large");
        write_large(&large);
        let small = scratch.path().join("small");
        write_small(&small);
        let large = Timings::of(copies(&large, scratch.path()));
        let small = Timings::of(copies(&small, scratch.path()));
        for (stage, large, small) in [
            ("finished", large.finished, small.finished),
            ("synced", large.synced, small.synced),
        ] {
            println!(
                "| {} | {stage} | {:.3} s | {:.3} s |",
                root.display(),
                large.as_secs_f64(),
                small.as_secs_f64()
            );
        }
    }
}

struct Timings {
    finished: Duration,
    synced: Duration,
}

impl Timings {
    fn of(rounds: Vec<(Duration, Duration)>) -> Timings {
        let (finished, synced) = rounds.into_iter().unzip();
        Timings {
            finished: median(finished),
            synced: median(synced),
        }
    }
}

fn copies(source: &Path, scratch: &Path) -> Vec<(Duration, Duration)> {
    (0..ROUNDS)
        .map(|round| {
            let into = scratch.join(format!("copy-{round}"));
            std::fs::create_dir(&into).expect("a destination folder");
            rustix::fs::sync();
            let started = Instant::now();
            let outcome = rikka_file_operations::run(
                Arc::new(Local),
                Task::Copy {
                    sources: vec![source.to_path_buf()],
                    into: into.clone(),
                },
            )
            .wait();
            let finished = started.elapsed();
            rustix::fs::sync();
            let synced = started.elapsed();
            assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
            std::fs::remove_dir_all(&into).expect("the copy removed");
            (finished, synced)
        })
        .collect()
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn write_large(path: &Path) {
    let mut file = std::fs::File::create(path).expect("the large file");
    let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
    let mut block = vec![0; BLOCK_BYTES];
    for _ in 0..LARGE_BYTES / BLOCK_BYTES {
        noise.fill(&mut block);
        file.write_all(&block).expect("the large file written");
    }
}

fn write_small(folder: &Path) {
    std::fs::create_dir(folder).expect("the small files folder");
    let mut noise = Noise(0x2545_f491_4f6c_dd1d);
    let mut contents = vec![0; SMALL_BYTES];
    for index in 0..SMALL_FILES {
        let length = 1 + index * 7919 % SMALL_BYTES;
        noise.fill(&mut contents[..length]);
        std::fs::write(folder.join(format!("file-{index:05}")), &contents[..length])
            .expect("a small file");
    }
}

struct Noise(u64);

impl Noise {
    fn fill(&mut self, bytes: &mut [u8]) {
        for chunk in bytes.chunks_mut(8) {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            chunk.copy_from_slice(&self.0.to_le_bytes()[..chunk.len()]);
        }
    }
}
