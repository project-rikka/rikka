use std::io;
use std::path::Path;

pub(crate) const TEMPORARY: &str = ".rikka/tmp";

const IGNORE: &str = ".gitignore";

const EVERYTHING: &str = "*\n";

pub(crate) fn make(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;

    let ignore = folder.join(IGNORE);
    match ignore.exists() {
        true => Ok(()),
        false => std::fs::write(ignore, EVERYTHING),
    }
}
