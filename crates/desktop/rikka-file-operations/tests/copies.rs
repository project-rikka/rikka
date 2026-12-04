use std::fs::{File, Permissions};
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rikka_file_operations::Task;

use crate::support::{read, run};

const SPANNING_RANGES: usize = 9 * 1024 * 1024 + 4097;
const SPARSE_LENGTH: u64 = 3 * 1024 * 1024;
const MEMORY_FOLDER: &str = "/dev/shm";

#[test]
fn every_copy_path_lands_the_same_file() {
    let disk = tempfile::tempdir().expect("a folder");
    let memory = tempfile::tempdir_in(MEMORY_FOLDER).expect("a folder in memory");
    let cases = [
        ("within one filesystem", disk.path(), disk.path()),
        (
            "within tmpfs, which cannot clone",
            memory.path(),
            memory.path(),
        ),
        (
            "across filesystems, which the kernel refuses",
            memory.path(),
            disk.path(),
        ),
    ];
    for (index, (case, from, to)) in cases.into_iter().enumerate() {
        let sources = originals(&from.join(format!("{index}-sources")));
        let into = to.join(format!("{index}-copies"));
        std::fs::create_dir(&into).expect("the destination folder");

        let operation = run(Task::Copy {
            sources: sources.clone(),
            into: into.clone(),
        });
        let outcome = operation.wait();

        assert!(
            outcome.failures.is_empty(),
            "{case}: {:?}",
            outcome.failures
        );
        let progress = operation.snapshot().progress;
        let total: u64 = sources.iter().map(|source| length(source)).sum();
        assert_eq!(progress.bytes_done, total, "{case}: bytes reported");
        for source in &sources {
            let copy = into.join(source.file_name().expect("a name"));
            let name = copy.display();
            assert!(read(source) == read(&copy), "{case}: {name} bytes");
            let (original, landed) = (metadata(source), metadata(&copy));
            assert_eq!(landed.len(), original.len(), "{case}: {name} length");
            assert_eq!(
                landed.mode() & 0o7777,
                original.mode() & 0o7777,
                "{case}: {name} mode"
            );
            assert_eq!(
                landed.modified().expect("a time"),
                original.modified().expect("a time"),
                "{case}: {name} modified"
            );
        }
    }
}

fn originals(folder: &Path) -> Vec<PathBuf> {
    std::fs::create_dir(folder).expect("the source folder");
    let spanning: Vec<u8> = (0..SPANNING_RANGES)
        .map(|index| (index * 31 % 251) as u8)
        .collect();
    let files = [
        ("empty", 0o644, Vec::new()),
        ("small", 0o640, b"a few words\n".to_vec()),
        ("spanning", 0o600, spanning),
    ];
    let mut written: Vec<PathBuf> = files
        .into_iter()
        .map(|(name, mode, contents)| {
            let path = folder.join(name);
            std::fs::write(&path, contents).expect("a source file");
            std::fs::set_permissions(&path, Permissions::from_mode(mode)).expect("a mode");
            path
        })
        .collect();
    written.push(sparse(&folder.join("sparse")));
    let modified = SystemTime::UNIX_EPOCH + Duration::new(1_600_000_000, 123_456_789);
    for path in &written {
        File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(modified))
            .expect("a modification time");
    }
    written
}

fn sparse(path: &Path) -> PathBuf {
    let mut file = File::create(path).expect("a sparse file");
    file.set_len(SPARSE_LENGTH).expect("a length");
    for offset in [0, SPARSE_LENGTH / 2, SPARSE_LENGTH - 5] {
        file.seek(SeekFrom::Start(offset)).expect("a position");
        file.write_all(b"data!").expect("some data");
    }
    path.to_path_buf()
}

fn metadata(path: &Path) -> std::fs::Metadata {
    std::fs::metadata(path).expect("the file")
}

fn length(path: &Path) -> u64 {
    metadata(path).len()
}
