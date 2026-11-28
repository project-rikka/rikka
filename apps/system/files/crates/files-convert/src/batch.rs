use rikka_sync::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use files_core::Location;
use files_vfs::{Failure, Outcome, Reporter};

use crate::error::ConvertError;
use crate::progress::{Counter, Watch};

pub(crate) fn each(
    reporter: &Reporter,
    sources: &[PathBuf],
    workers: usize,
    one: impl Fn(&Path, &Watch) -> Result<(), ConvertError> + Sync,
) -> Outcome {
    let sizes: Vec<u64> = sources
        .iter()
        .map(|source| source.metadata().map_or(0, |metadata| metadata.len()))
        .collect();
    let counter = Counter::new(reporter, sizes.len() as u64, sizes.iter().sum());
    let failures = Mutex::new(Vec::new());
    let work = |index: usize| {
        if counter.is_cancelled() {
            return;
        }
        let source = &sources[index];
        match one(source, &Watch::new(&counter, sizes[index])) {
            Ok(()) => counter.finished(sizes[index]),
            Err(ConvertError::Cancelled) => {}
            Err(error) => {
                let at = Location::from_path(source);
                let failure = Failure::new(at.clone(), error.at(&at));
                failures.lock().push(failure);
                counter.finished(sizes[index]);
            }
        }
    };

    let workers = workers.min(sources.len());
    if workers > 1 {
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= sources.len() {
                            break;
                        }
                        work(index);
                    }
                });
            }
        });
    } else {
        (0..sources.len()).for_each(work);
    }

    Outcome {
        cancelled: reporter.is_cancelled(),
        failures: failures.into_inner(),
        ..Outcome::default()
    }
}
