use std::fs::File;
use std::io;
use std::path::PathBuf;

/// Creates the first of `candidates` that does not exist yet, never touching an existing file.
pub fn create_unused(candidates: impl IntoIterator<Item = PathBuf>) -> io::Result<(PathBuf, File)> {
    let mut last = None;
    for candidate in candidates {
        match File::create_new(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = Some(candidate),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        match last {
            Some(last) => format!("every name up to {} is taken", last.display()),
            None => "no file name to create".to_owned(),
        },
    ))
}
