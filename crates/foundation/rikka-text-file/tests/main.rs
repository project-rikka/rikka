mod reading;
mod writing;

use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rikka-text-file-{name}"));
    let _ = std::fs::remove_file(&path);
    path
}
