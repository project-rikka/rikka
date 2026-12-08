use std::collections::HashMap;
use std::io::Cursor;

use files_media::{Error, split_wim, swm_name};

use crate::support::pattern;

const HEADER: usize = 208;
const ENTRY: usize = 50;

struct Resource {
    stored: u64,
    flags: u8,
    offset: u64,
}

fn resource(bytes: &[u8]) -> Resource {
    let mut stored = [0; 8];
    stored[..7].copy_from_slice(&bytes[..7]);
    Resource {
        stored: u64::from_le_bytes(stored),
        flags: bytes[7],
        offset: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
    }
}

fn encode(stored: u64, flags: u8, offset: u64, original: u64) -> Vec<u8> {
    let mut bytes = stored.to_le_bytes()[..7].to_vec();
    bytes.push(flags);
    bytes.extend_from_slice(&offset.to_le_bytes());
    bytes.extend_from_slice(&original.to_le_bytes());
    bytes
}

fn xml(total: &str) -> Vec<u8> {
    let text = format!("<WIM><TOTALBYTES>{total}</TOTALBYTES><IMAGE INDEX=\"1\"></IMAGE></WIM>");
    let mut bytes = 0xFEFFu16.to_le_bytes().to_vec();
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn xml_text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .skip(1)
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units).unwrap()
}

fn wim(blobs: &[(Vec<u8>, bool)], solid: bool) -> Vec<u8> {
    let mut bytes = vec![0; HEADER];
    bytes[..8].copy_from_slice(b"MSWIM\0\0\0");
    bytes[8..12].copy_from_slice(&208u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&0x10d00u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&0x0004_0042u32.to_le_bytes());
    bytes[24..40].fill(0xAB);
    bytes[40..42].copy_from_slice(&1u16.to_le_bytes());
    bytes[42..44].copy_from_slice(&1u16.to_le_bytes());
    let images = blobs.iter().filter(|(_, metadata)| *metadata).count() as u32;
    bytes[44..48].copy_from_slice(&images.to_le_bytes());
    let mut table = Vec::new();
    let mut first_metadata = None;
    for (index, (data, metadata)) in blobs.iter().enumerate() {
        let offset = bytes.len() as u64;
        let mut flags = 0x04;
        if *metadata {
            flags |= 0x02;
        }
        if solid && !*metadata {
            flags |= 0x10;
        }
        let header = encode(data.len() as u64, flags, offset, data.len() as u64 * 2);
        if *metadata && first_metadata.is_none() {
            first_metadata = Some(header.clone());
        }
        table.extend_from_slice(&header);
        table.extend_from_slice(&1u16.to_le_bytes());
        table.extend_from_slice(&1u32.to_le_bytes());
        table.extend_from_slice(&[index as u8; 20]);
        bytes.extend_from_slice(data);
    }
    let table_offset = bytes.len() as u64;
    bytes.extend_from_slice(&table);
    let xml_bytes = xml("999");
    let xml_offset = bytes.len() as u64;
    bytes.extend_from_slice(&xml_bytes);
    bytes[48..72].copy_from_slice(&encode(
        table.len() as u64,
        0,
        table_offset,
        table.len() as u64,
    ));
    bytes[72..96].copy_from_slice(&encode(
        xml_bytes.len() as u64,
        0,
        xml_offset,
        xml_bytes.len() as u64,
    ));
    bytes[96..120].copy_from_slice(&first_metadata.unwrap());
    bytes[120..124].copy_from_slice(&1u32.to_le_bytes());
    bytes
}

fn split(source: &[u8], limit: u64) -> Result<Vec<Vec<u8>>, Error> {
    split_wim(
        &mut Cursor::new(source),
        limit,
        |_| Ok(Vec::new()),
        |_| Ok(()),
    )
}

#[test]
fn split_parts_hold_every_blob_once_with_metadata_first() {
    let blobs: Vec<(Vec<u8>, bool)> = vec![
        (pattern(3000, 1), true),
        (pattern(9000, 2), false),
        (pattern(2500, 3), true),
        (pattern(7000, 4), false),
        (pattern(12000, 5), false),
        (pattern(4000, 6), false),
    ];
    let source = wim(&blobs, false);
    let parts = split(&source, 16_000).expect("the wim splits");
    assert!(parts.len() >= 3, "{} parts", parts.len());

    let mut seen: HashMap<u8, usize> = HashMap::new();
    for (index, part) in parts.iter().enumerate() {
        let number = index as u16 + 1;
        assert_eq!(&part[..8], b"MSWIM\0\0\0");
        assert_eq!(u16::from_le_bytes([part[40], part[41]]), number);
        assert_eq!(
            usize::from(u16::from_le_bytes([part[42], part[43]])),
            parts.len()
        );
        let flags = u32::from_le_bytes(part[16..20].try_into().unwrap());
        assert_ne!(flags & 0x8, 0, "part {number} is marked spanned");
        assert_eq!(&part[24..40], &[0xAB; 16]);
        assert!(part[124..148].iter().all(|byte| *byte == 0));

        let table = resource(&part[48..72]);
        let entries = &part[table.offset as usize..(table.offset + table.stored) as usize];
        let mut metadata_order = Vec::new();
        for entry in entries.as_chunks::<ENTRY>().0 {
            let blob = resource(&entry[..24]);
            assert_eq!(u16::from_le_bytes([entry[24], entry[25]]), number);
            let id = entry[30];
            let (data, metadata) = &blobs[usize::from(id)];
            assert_eq!(
                &part[blob.offset as usize..(blob.offset + blob.stored) as usize],
                &data[..]
            );
            assert_eq!(blob.flags & 0x02 != 0, *metadata);
            if *metadata {
                assert_eq!(number, 1, "metadata stays in the first part");
                metadata_order.push(id);
            }
            *seen.entry(id).or_default() += 1;
        }
        if number == 1 {
            assert_eq!(metadata_order, [0, 2]);
            let boot = resource(&part[96..120]);
            let first = resource(&entries[..24]);
            assert_eq!(boot.offset, first.offset);
        } else {
            assert_eq!(resource(&part[96..120]).stored, 0);
        }

        let xml_resource = resource(&part[72..96]);
        let text = xml_text(
            &part[xml_resource.offset as usize
                ..(xml_resource.offset + xml_resource.stored) as usize],
        );
        assert!(
            text.contains(&format!("<TOTALBYTES>{}</TOTALBYTES>", xml_resource.offset)),
            "{text}"
        );
        assert_eq!(part.len() as u64, xml_resource.offset + xml_resource.stored);
    }
    assert_eq!(seen.len(), blobs.len());
    assert!(seen.values().all(|count| *count == 1));
}

#[test]
fn resource_larger_than_a_part_is_refused() {
    let source = wim(&[(pattern(100, 1), true), (pattern(5000, 2), false)], false);
    assert!(matches!(split(&source, 4000), Err(Error::Wim(_))));
}

#[test]
fn small_wim_stays_one_part() {
    let source = wim(&[(pattern(100, 1), true), (pattern(200, 2), false)], false);
    let parts = split(&source, 1 << 20).expect("the wim splits");
    assert_eq!(parts.len(), 1);
}

#[test]
fn solid_wim_cannot_be_split() {
    let source = wim(&[(pattern(100, 1), true), (pattern(200, 2), false)], true);
    assert!(matches!(split(&source, 1 << 20), Err(Error::Wim(_))));
}

#[test]
fn swm_names_follow_windows_setup() {
    assert_eq!(swm_name("install", 1), "install.swm");
    assert_eq!(swm_name("install", 2), "install2.swm");
    assert_eq!(swm_name("install", 12), "install12.swm");
}
