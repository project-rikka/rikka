use std::path::PathBuf;

const COMPOSITOR: &str = "rikka-compositor";

pub(crate) fn compositor() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(COMPOSITOR)))
        .filter(|path| path.is_file())
        .or_else(|| rikka_open::find(COMPOSITOR))
        .unwrap_or_else(|| PathBuf::from(COMPOSITOR))
}

pub(crate) fn prefix() -> Option<PathBuf> {
    let compositor = std::fs::canonicalize(compositor()).ok()?;
    Some(compositor.parent()?.parent()?.to_path_buf())
}
