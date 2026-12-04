#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::is_same_file;
#[cfg(windows)]
pub use windows::is_same_file;
