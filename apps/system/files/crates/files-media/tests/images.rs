use std::path::Path;

use files_media::{BackupFormat, Image, Layout, Method, is_disc_image, is_image};

use crate::support::{iso, partitioned};

fn inspect(bytes: &[u8], name: &str) -> Image {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join(name);
    std::fs::write(&path, bytes).expect("the image is written");
    Image::inspect(&path).expect("the image is inspected")
}

#[test]
fn partitioned_images_write_raw() {
    let image = inspect(&partitioned(1 << 20), "linux.iso");
    assert_eq!(image.layout, Layout::Partitioned);
    assert_eq!(image.method(), Method::Raw);
    assert_eq!(image.content_size(), Some(1 << 20));
}

#[test]
fn uefi_only_isos_extract() {
    let image = inspect(&iso("CCCOMA_X64FRE_EN-US_DV9", true), "windows.iso");
    assert_eq!(image.layout, Layout::Iso { uefi: true });
    assert_eq!(image.label.as_deref(), Some("CCCOMA_X64FRE_EN-US_DV9"));
    assert_eq!(image.method(), Method::Extract);
}

#[test]
fn bios_only_isos_write_raw() {
    let image = inspect(&iso("DATA", false), "data.iso");
    assert_eq!(image.layout, Layout::Iso { uefi: false });
    assert_eq!(image.method(), Method::Raw);
}

#[test]
fn compressed_images_are_probed_through_decoder() {
    let compressed = zstd::encode_all(&partitioned(1 << 20)[..], 3).expect("zstd encodes");
    let image = inspect(&compressed, "raspios.img.zst");
    assert!(image.compression.is_some());
    assert_eq!(image.layout, Layout::Partitioned);
    assert_eq!(image.content_size(), None);
}

#[test]
fn image_names_are_recognized() {
    for (name, image, disc) in [
        ("ubuntu.iso", true, true),
        ("Win11.ISO", true, true),
        ("raspios.img.xz", true, false),
        ("disk.raw.zst", true, false),
        ("disk.img.gz", true, false),
        ("photos.zip", false, false),
        ("notes.xz", false, false),
        (".iso", false, false),
    ] {
        assert_eq!(is_image(name), image, "{name} as image");
        assert_eq!(is_disc_image(name), disc, "{name} as disc");
    }
}

#[test]
fn backup_formats_follow_extensions() {
    assert_eq!(
        BackupFormat::from_path(Path::new("/tmp/stick.img")),
        Some(BackupFormat::Raw)
    );
    assert_eq!(
        BackupFormat::from_path(Path::new("/tmp/stick.IMG.zst")),
        Some(BackupFormat::Zstd)
    );
    assert_eq!(BackupFormat::from_path(Path::new("/tmp/stick.zst")), None);
    assert_eq!(BackupFormat::from_path(Path::new("/tmp/stick.iso")), None);
}
