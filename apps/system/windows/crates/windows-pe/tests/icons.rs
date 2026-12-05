use windows_pe::{Error, IconGroup, Pe, Rgba};

use crate::support::{Builder, Entry, Resource, dib_icon, fixture, group_icon, png_icon};

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;

fn compiled_group(image: &[u8]) -> IconGroup<'_> {
    let pe = Pe::parse(image).unwrap();
    let mut groups = pe.resources().unwrap().icon_groups();
    assert_eq!(groups.len(), 1);
    groups.remove(0)
}

fn pixel(rgba: &Rgba, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * rgba.width + x) * 4) as usize;
    rgba.pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn compiled_group_lists_its_images() {
    let image = fixture("app.exe");
    let group = compiled_group(&image);
    let listed: Vec<_> = group
        .images()
        .iter()
        .map(|icon| (icon.width, icon.height, icon.bit_depth, icon.is_png()))
        .collect();
    assert_eq!(
        listed,
        [
            (16, 16, 8, false),
            (32, 32, 32, false),
            (48, 48, 24, false),
            (256, 256, 32, true)
        ]
    );
}

#[test]
fn best_prefers_the_smallest_image_that_covers_the_size() {
    let image = fixture("app.exe");
    let group = compiled_group(&image);
    let cases = [
        (1, 16),
        (16, 16),
        (17, 32),
        (32, 32),
        (40, 48),
        (64, 256),
        (4096, 256),
    ];
    for (requested, expected) in cases {
        assert_eq!(
            group.best(requested).map(|icon| icon.width),
            Some(expected),
            "{requested}"
        );
    }
}

#[test]
fn dib_icons_decode_with_alpha_and_mask() {
    let image = fixture("app.exe");
    let group = compiled_group(&image);

    let thirty_two = group.rgba(32).unwrap();
    assert_eq!((thirty_two.width, thirty_two.height), (32, 32));
    assert_eq!(pixel(&thirty_two, 0, 0), [220, 120, 30, 128]);
    assert_eq!(pixel(&thirty_two, 5, 0), [220, 120, 30, 128]);
    assert_eq!(pixel(&thirty_two, 3, 3), [220, 120, 30, 255]);

    let sixteen = group.rgba(16).unwrap();
    assert_eq!((sixteen.width, sixteen.height), (16, 16));
    assert_eq!(pixel(&sixteen, 0, 0)[3], 0);
    assert_eq!(pixel(&sixteen, 1, 1)[3], 0);
    assert_eq!(pixel(&sixteen, 2, 0)[3], 255);
    assert_eq!(pixel(&sixteen, 0, 2)[3], 255);
    let index = 5 * 255 / 15;
    assert_eq!(
        pixel(&sixteen, 5, 9),
        [(200 - index * 150 / 255) as u8, 40, index as u8, 255]
    );

    let forty_eight = group.rgba(48).unwrap();
    assert_eq!((forty_eight.width, forty_eight.height), (48, 48));
    assert_eq!(pixel(&forty_eight, 0, 0)[3], 0);
    assert_eq!(pixel(&forty_eight, 10, 10), [220, 120, 30, 255]);
}

#[test]
fn png_icons_decode() {
    let image = fixture("app.exe");
    let group = compiled_group(&image);
    let large = group.rgba(256).unwrap();
    assert_eq!((large.width, large.height), (256, 256));
    assert_eq!(pixel(&large, 100, 200), [200, 50, 50, 255]);
}

#[test]
fn ico_blob_matches_the_source_icon() {
    let image = fixture("app.exe");
    let group = compiled_group(&image);
    assert_eq!(group.to_ico(), fixture("app.ico"));
    let decoded = rikka_image::read(group.to_ico().as_slice())
        .decode()
        .unwrap();
    assert_eq!(decoded.dimensions(), (256, 256));
}

fn tiny_pe(entries: &[Entry], icons: Vec<Vec<u8>>) -> Vec<u8> {
    let mut builder = Builder::new();
    builder
        .resources
        .push(Resource::new(RT_GROUP_ICON, 1, 0, group_icon(entries)));
    for (entry, data) in entries.iter().zip(icons) {
        builder
            .resources
            .push(Resource::new(RT_ICON, u32::from(entry.id), 0, data));
    }
    builder.build()
}

fn gradient(x: u32, y: u32) -> [u8; 4] {
    [(x + y) as u8 & 1, 0, 0, 0]
}

#[test]
fn small_depths_decode() {
    let four_bit = dib_icon(8, 8, 4, |_, _| false, |x, _| [(x % 16) as u8, 0, 0, 0]);
    let one_bit = dib_icon(16, 16, 1, |x, _| x == 15, gradient);
    let true_color = dib_icon(
        5,
        3,
        24,
        |_, _| false,
        |x, y| [x as u8 * 10, y as u8 * 10, 7, 0],
    );
    let entries = [
        Entry {
            width: 8,
            height: 8,
            depth: 4,
            id: 1,
        },
        Entry {
            width: 16,
            height: 16,
            depth: 1,
            id: 2,
        },
        Entry {
            width: 5,
            height: 3,
            depth: 24,
            id: 3,
        },
    ];
    let image = tiny_pe(&entries, vec![four_bit, one_bit, true_color]);
    let group = compiled_group(&image);

    let four = group.images()[0].decode().unwrap();
    assert_eq!(
        pixel(&four, 3, 0),
        [(255 - 3 * 255 / 15) as u8, 0, (3 * 255 / 15) as u8, 255]
    );
    assert_eq!(pixel(&four, 0, 7), [255, 0, 0, 255]);

    let one = group.images()[1].decode().unwrap();
    assert_eq!(pixel(&one, 14, 3)[3], 255);
    assert_eq!(pixel(&one, 15, 3)[3], 0);
    assert_eq!(pixel(&one, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&one, 1, 0), [0, 0, 255, 255]);

    let color = group.images()[2].decode().unwrap();
    assert_eq!((color.width, color.height), (5, 3));
    assert_eq!(pixel(&color, 4, 2), [7, 20, 40, 255]);
}

#[test]
fn thirty_two_bit_without_alpha_uses_the_mask() {
    let icon = dib_icon(4, 4, 32, |x, _| x == 0, |_, _| [1, 2, 3, 0]);
    let entries = [Entry {
        width: 4,
        height: 4,
        depth: 32,
        id: 1,
    }];
    let image = tiny_pe(&entries, vec![icon]);
    let rgba = compiled_group(&image).rgba(4).unwrap();
    assert_eq!(pixel(&rgba, 0, 0)[3], 0);
    assert_eq!(pixel(&rgba, 1, 0), [3, 2, 1, 255]);
}

#[test]
fn embedded_png_of_any_size_decodes() {
    let entries = [Entry {
        width: 20,
        height: 20,
        depth: 32,
        id: 1,
    }];
    let image = tiny_pe(&entries, vec![png_icon(20, [9, 8, 7, 255])]);
    let rgba = compiled_group(&image).rgba(20).unwrap();
    assert_eq!(
        (rgba.width, rgba.height, pixel(&rgba, 3, 3)),
        (20, 20, [9, 8, 7, 255])
    );
}

#[test]
fn undecodable_best_falls_back_to_the_next_image() {
    let good = dib_icon(16, 16, 32, |_, _| false, |_, _| [1, 2, 3, 255]);
    let entries = [
        Entry {
            width: 16,
            height: 16,
            depth: 32,
            id: 1,
        },
        Entry {
            width: 32,
            height: 32,
            depth: 32,
            id: 2,
        },
    ];
    let image = tiny_pe(&entries, vec![good, vec![0xff; 12]]);
    let group = compiled_group(&image);
    assert_eq!(group.best(32).map(|icon| icon.width), Some(32));
    assert_eq!(group.rgba(32).unwrap().width, 16);
}

#[test]
fn unreadable_icons_report_why() {
    let cases: [(&str, Vec<u8>, Error); 5] = [
        ("garbage", vec![0xff; 12], Error::IconImage),
        ("sixteen bit", depth_16(), Error::IconBitDepth(16)),
        (
            "huge",
            dib_header(5000, 10, 32),
            Error::IconSize {
                width: 5000,
                height: 5,
            },
        ),
        ("no pixels", dib_header(32, 64, 32), Error::IconImage),
        ("empty", Vec::new(), Error::IconImage),
    ];
    for (name, data, expected) in cases {
        let entries = [Entry {
            width: 32,
            height: 32,
            depth: 32,
            id: 1,
        }];
        let image = tiny_pe(&entries, vec![data]);
        let group = compiled_group(&image);
        assert_eq!(group.images()[0].decode().err(), Some(expected), "{name}");
    }
}

fn dib_header(width: i32, height: i32, depth: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&depth.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    out
}

fn depth_16() -> Vec<u8> {
    let mut header = dib_header(4, 8, 16);
    header.extend_from_slice(&[0; 64]);
    header
}

#[test]
fn groups_without_images_are_skipped() {
    let mut builder = Builder::new();
    builder.resources.push(Resource::new(
        RT_GROUP_ICON,
        1,
        0,
        group_icon(&[Entry {
            width: 16,
            height: 16,
            depth: 8,
            id: 9,
        }]),
    ));
    builder
        .resources
        .push(Resource::new(RT_GROUP_ICON, 2, 0, vec![1, 2, 3]));
    let image = builder.build();
    assert!(
        Pe::parse(&image)
            .unwrap()
            .resources()
            .unwrap()
            .icon_groups()
            .is_empty()
    );
}
