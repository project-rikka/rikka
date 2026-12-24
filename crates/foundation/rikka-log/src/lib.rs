use std::io::IsTerminal as _;

use tracing_subscriber::EnvFilter;

#[cfg(windows)]
mod detached;

/// Makes a Windows process without stderr keep its log file beside its
/// executable, falling back to the person's local application data when that
/// folder cannot be written. Linux logs to stderr either way.
///
/// Call it before anything installs logging.
pub fn keep_beside_program() {
    #[cfg(windows)]
    detached::keep_beside_program();
}

/// Logs to stderr. A reader of stderr that goes away only ends the log: reporting that a line
/// could not be written would panic on the same stderr and take the program down.
pub fn install(default_filter: &str) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter));
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .log_internal_errors(false);
    #[cfg(windows)]
    if let Some(log) = detached::log_file() {
        let installed = subscriber
            .with_writer(std::sync::Mutex::new(log.file))
            .with_ansi(false)
            .try_init();
        if installed.is_ok()
            && let Some(error) = log.refused_beside_program
        {
            tracing::warn!("failed to open log beside program: {error}");
        }
        return;
    }
    let already_installed = subscriber
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .try_init();
    drop(already_installed);
}
