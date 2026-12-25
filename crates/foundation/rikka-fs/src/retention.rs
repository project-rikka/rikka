use std::cmp::Reverse;
use std::io::{self, ErrorKind};
use std::path::Path;

/// How many files a folder keeps, and how many bytes they may add up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retention {
    pub files: usize,
    pub bytes: u64,
}

impl Retention {
    /// Removes the oldest files directly in `folder` that are past the limits. Only files for which
    /// `counts` holds are looked at, and those for which `is_spared` holds stay even so. A file that
    /// cannot be removed does not stop the others; the first such failure is returned.
    pub fn enforce(
        self,
        folder: &Path,
        counts: impl Fn(&Path) -> bool,
        is_spared: impl Fn(&Path) -> bool,
    ) -> io::Result<()> {
        let mut files: Vec<_> = std::fs::read_dir(folder)?
            .flatten()
            .map(|entry| (entry.path(), entry))
            .filter(|(path, _)| counts(path))
            .filter_map(|(path, entry)| {
                let about = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
                Some((about.modified().ok()?, about.len(), path))
            })
            .collect();
        files.sort_unstable_by_key(|(modified, _, _)| Reverse(*modified));

        let mut total = 0;
        let mut outcome = Ok(());
        for (nth, (_, bytes, path)) in files.into_iter().enumerate() {
            total += bytes;
            if (nth < self.files && total <= self.bytes) || is_spared(&path) {
                continue;
            }
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    outcome = outcome.and(Err(error));
                }
                Ok(()) | Err(_) => {}
            }
        }
        outcome
    }
}
