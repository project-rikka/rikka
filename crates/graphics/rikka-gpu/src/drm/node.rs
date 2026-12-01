use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::PathBuf;

const DRI: &str = "/dev/dri";

#[must_use]
pub fn device_node(major: u32, minor: u32) -> Option<PathBuf> {
    let device = libc::makedev(major, minor);
    std::fs::read_dir(DRI)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            std::fs::metadata(path).is_ok_and(|metadata| {
                metadata.file_type().is_char_device() && metadata.rdev() == device
            })
        })
}
