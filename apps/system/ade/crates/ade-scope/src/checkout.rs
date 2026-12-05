use std::path::{Path, PathBuf};

const GIT: &str = ".git";

const GIT_DIR: &str = "gitdir:";

const COMMON_DIR: &str = "commondir";

pub(crate) fn main(project: &Path) -> PathBuf {
    linked_main(project).unwrap_or_else(|| project.to_path_buf())
}

fn linked_main(project: &Path) -> Option<PathBuf> {
    let link = std::fs::read_to_string(project.join(GIT)).ok()?;
    let git_dir = project.join(link.strip_prefix(GIT_DIR)?.trim());
    let common = std::fs::read_to_string(git_dir.join(COMMON_DIR)).ok()?;
    let common_dir = git_dir.join(common.trim()).canonicalize().ok()?;
    match common_dir.file_name()? == GIT {
        true => common_dir.parent().map(Path::to_path_buf),
        false => None,
    }
}
