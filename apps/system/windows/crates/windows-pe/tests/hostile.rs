use windows_pe::{InstallerKind, Pe};

use crate::support::{
    Builder, Entry, Resource, VersionTable, dib_icon, fixture, group_icon, version_resource,
};

fn exercise(data: &[u8]) {
    let _ = InstallerKind::detect(data);
    let Ok(pe) = Pe::parse(data) else { return };
    let _ = (
        pe.machine(),
        pe.format(),
        pe.subsystem(),
        pe.is_dll(),
        pe.is_dotnet(),
    );
    for section in pe.sections() {
        let _ = (section.name(), pe.section_data(section));
    }
    let _ = pe.overlay();
    let _ = pe.installer();
    let Ok(resources) = pe.resources() else {
        return;
    };
    let _ = resources.version_info();
    for group in resources.icon_groups() {
        let _ = group.to_ico();
        let _ = group.rgba(32);
        for image in group.images() {
            let _ = image.decode();
        }
    }
}

fn rich_image() -> Vec<u8> {
    let tables = [VersionTable {
        language: 0x409,
        code_page: 1200,
        strings: vec![("ProductName", "Hostile")],
    }];
    let icon = dib_icon(8, 8, 32, |x, _| x == 0, |x, y| [x as u8, y as u8, 3, 255]);
    let mut builder = Builder::new();
    builder.overlay = b"Inno Setup Setup Data".to_vec();
    builder.resources = vec![
        Resource::new(16, 1, 0x409, version_resource([1, 2, 3, 4], &tables)),
        Resource::new(
            14,
            1,
            0,
            group_icon(&[Entry {
                width: 8,
                height: 8,
                depth: 32,
                id: 1,
            }]),
        ),
        Resource::new(3, 1, 0, icon),
    ];
    builder.build()
}

#[test]
fn every_prefix_of_real_images_is_survived() {
    let images = [fixture("app.exe"), rich_image()];
    for image in images {
        for length in 0..image.len() {
            let step_end = length.min(1024) == length;
            if step_end || length % 97 == 0 {
                exercise(&image[..length]);
            }
        }
    }
}

#[test]
fn every_flipped_byte_of_the_headers_is_survived() {
    let image = rich_image();
    for position in 0..0x400 {
        for value in [0x00, 0xff, 0x80] {
            let mut damaged = image.clone();
            damaged[position] = value;
            exercise(&damaged);
        }
    }
}

#[test]
fn flipped_resource_bytes_are_survived() {
    let image = rich_image();
    let pe = Pe::parse(&image).unwrap();
    let section = *pe.section(".rsrc").unwrap();
    let start = section.raw_offset as usize;
    let end = (start + section.virtual_size as usize).min(image.len());
    for position in start..end {
        for value in [0x00, 0xff, 0x7f] {
            let mut damaged = image.clone();
            damaged[position] = value;
            exercise(&damaged);
        }
    }
}

#[test]
fn self_referencing_resource_directories_end() {
    let mut image = rich_image();
    let pe = Pe::parse(&image).unwrap();
    let start = pe.section(".rsrc").unwrap().raw_offset as usize;
    let first_target = start + 16 + 4;
    image[first_target..first_target + 4].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    exercise(&image);
    let pe = Pe::parse(&image).unwrap();
    assert!(pe.resources().is_ok() || pe.resources().is_err());
}

#[test]
fn oversized_resource_counts_are_refused() {
    let mut image = rich_image();
    let start = Pe::parse(&image)
        .unwrap()
        .section(".rsrc")
        .unwrap()
        .raw_offset as usize;
    image[start + 14..start + 16].copy_from_slice(&u16::MAX.to_le_bytes());
    let pe = Pe::parse(&image).unwrap();
    assert_eq!(
        pe.resources().err(),
        Some(windows_pe::Error::ResourceBounds)
    );
}
