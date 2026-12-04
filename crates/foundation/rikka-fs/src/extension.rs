use std::path::{Path, PathBuf};

#[must_use]
pub fn with_extension(path: &Path, extension: &str) -> PathBuf {
    let fits = path
        .extension()
        .is_some_and(|current| current.eq_ignore_ascii_case(extension));
    match fits {
        true => path.to_path_buf(),
        false => {
            let mut named = path.as_os_str().to_owned();
            named.push(".");
            named.push(extension);
            PathBuf::from(named)
        }
    }
}
