pub(crate) const SMALL_IMAGE: &[u8] = b"sixteen pixel image";
pub(crate) const LARGE_IMAGE: &[u8] = b"thirty-two pixel image bytes";
pub(crate) const GROUP_ID: u16 = 101;

const SECTION_ADDRESS: u32 = 0x1000;
const SECTION_FILE_OFFSET: usize = 0x200;
const ENGLISH: u32 = 0x409;

type Resource = (u16, Vec<u8>);

fn push16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn pad4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn utf16z(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for unit in text.encode_utf16().chain(std::iter::once(0)) {
        push16(&mut out, unit);
    }
    out
}

fn version_block(
    key: &str,
    value: &[u8],
    value_length: u16,
    text: bool,
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut out = vec![0; 6];
    out.extend_from_slice(&utf16z(key));
    pad4(&mut out);
    out.extend_from_slice(value);
    pad4(&mut out);
    for child in children {
        out.extend_from_slice(child);
    }
    let length = u16::try_from(out.len()).unwrap();
    out[0..2].copy_from_slice(&length.to_le_bytes());
    out[2..4].copy_from_slice(&value_length.to_le_bytes());
    out[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    pad4(&mut out);
    out
}

fn string_entry(key: &str, value: &str) -> Vec<u8> {
    let encoded = utf16z(value);
    let units = u16::try_from(encoded.len() / 2).unwrap();
    version_block(key, &encoded, units, true, &[])
}

fn string_table(language: &str, product: &str) -> Vec<u8> {
    version_block(
        language,
        &[],
        0,
        true,
        &[
            string_entry("CompanyName", "Rikka"),
            string_entry("FileDescription", "Test launcher"),
            string_entry("ProductName", product),
        ],
    )
}

fn version_resource() -> Vec<u8> {
    let info = version_block(
        "StringFileInfo",
        &[],
        0,
        true,
        &[
            string_table("041104B0", "テストゲーム"),
            string_table("040904B0", "Rikka Test Game"),
        ],
    );
    version_block("VS_VERSION_INFO", &[0; 52], 52, false, &[info])
}

fn group_icon(images: &[(u8, &[u8], u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    push16(&mut out, 0);
    push16(&mut out, 1);
    push16(&mut out, u16::try_from(images.len()).unwrap());
    for &(size, image, id) in images {
        out.extend_from_slice(&[size, size, 0, 0]);
        push16(&mut out, 1);
        push16(&mut out, 32);
        push32(&mut out, u32::try_from(image.len()).unwrap());
        push16(&mut out, id);
    }
    out
}

pub(crate) fn expected_icon_file() -> Vec<u8> {
    let mut out = Vec::new();
    push16(&mut out, 0);
    push16(&mut out, 1);
    push16(&mut out, 2);
    let mut offset = 6 + 2 * 16;
    for (size, image) in [(16_u8, SMALL_IMAGE), (32, LARGE_IMAGE)] {
        out.extend_from_slice(&[size, size, 0, 0]);
        push16(&mut out, 1);
        push16(&mut out, 32);
        push32(&mut out, u32::try_from(image.len()).unwrap());
        push32(&mut out, u32::try_from(offset).unwrap());
        offset += image.len();
    }
    out.extend_from_slice(SMALL_IMAGE);
    out.extend_from_slice(LARGE_IMAGE);
    out
}

fn resource_section(types: &[(u16, Vec<Resource>)]) -> Vec<u8> {
    let directory = |entries: usize| 16 + entries * 8;
    let mut cursor = directory(types.len());
    let mut name_directories = Vec::new();
    for (_, names) in types {
        name_directories.push(cursor);
        cursor += directory(names.len());
    }
    let mut language_directories = Vec::new();
    for (_, names) in types {
        for _ in names {
            language_directories.push(cursor);
            cursor += directory(1);
        }
    }
    let mut data_entries = Vec::new();
    for _ in &language_directories {
        data_entries.push(cursor);
        cursor += 16;
    }
    let mut blobs = Vec::new();
    for (_, names) in types {
        for (_, blob) in names {
            cursor = cursor.next_multiple_of(4);
            blobs.push(cursor);
            cursor += blob.len();
        }
    }
    let mut out = vec![0; cursor];
    let write_directory = |out: &mut Vec<u8>, at: usize, entries: &[(u32, u32)]| {
        out[at + 14..at + 16].copy_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
        for (index, (name, target)) in entries.iter().enumerate() {
            let entry = at + 16 + index * 8;
            out[entry..entry + 4].copy_from_slice(&name.to_le_bytes());
            out[entry + 4..entry + 8].copy_from_slice(&target.to_le_bytes());
        }
    };
    let subdirectory = |offset: usize| u32::try_from(offset).unwrap() | 0x8000_0000;
    let root: Vec<(u32, u32)> = types
        .iter()
        .zip(&name_directories)
        .map(|((kind, _), &at)| (u32::from(*kind), subdirectory(at)))
        .collect();
    write_directory(&mut out, 0, &root);
    let mut leaf = 0;
    for ((_, names), &at) in types.iter().zip(&name_directories) {
        let mut entries = Vec::new();
        for (id, blob) in names {
            let language = language_directories[leaf];
            let data = data_entries[leaf];
            let blob_at = blobs[leaf];
            entries.push((u32::from(*id), subdirectory(language)));
            write_directory(
                &mut out,
                language,
                &[(ENGLISH, u32::try_from(data).unwrap())],
            );
            let address = SECTION_ADDRESS + u32::try_from(blob_at).unwrap();
            out[data..data + 4].copy_from_slice(&address.to_le_bytes());
            out[data + 4..data + 8]
                .copy_from_slice(&u32::try_from(blob.len()).unwrap().to_le_bytes());
            out[blob_at..blob_at + blob.len()].copy_from_slice(blob);
            leaf += 1;
        }
        write_directory(&mut out, at, &entries);
    }
    out
}

pub(crate) fn executable() -> Vec<u8> {
    let group = group_icon(&[(16, SMALL_IMAGE, 1), (32, LARGE_IMAGE, 2)]);
    executable_holding(&[
        (
            3,
            vec![(1, SMALL_IMAGE.to_vec()), (2, LARGE_IMAGE.to_vec())],
        ),
        (14, vec![(GROUP_ID, group)]),
        (16, vec![(1, version_resource())]),
    ])
}

pub(crate) fn executable_repeating_an_icon(times: u16, size: usize) -> Vec<u8> {
    let image = vec![7; size];
    let group = group_icon(&vec![(16, image.as_slice(), 1); usize::from(times)]);
    executable_holding(&[(3, vec![(1, image)]), (14, vec![(GROUP_ID, group)])])
}

fn executable_holding(resources: &[(u16, Vec<Resource>)]) -> Vec<u8> {
    let section = resource_section(resources);
    let section_size = u32::try_from(section.len()).unwrap();
    let mut out = vec![0_u8; SECTION_FILE_OFFSET];
    out[0..2].copy_from_slice(b"MZ");
    out[0x3c..0x40].copy_from_slice(&0x40_u32.to_le_bytes());
    out[0x40..0x44].copy_from_slice(b"PE\0\0");
    let coff = 0x44;
    out[coff..coff + 2].copy_from_slice(&0x8664_u16.to_le_bytes());
    out[coff + 2..coff + 4].copy_from_slice(&1_u16.to_le_bytes());
    out[coff + 16..coff + 18].copy_from_slice(&240_u16.to_le_bytes());
    let optional = coff + 20;
    out[optional..optional + 2].copy_from_slice(&0x20b_u16.to_le_bytes());
    out[optional + 108..optional + 112].copy_from_slice(&16_u32.to_le_bytes());
    let resource = optional + 112 + 2 * 8;
    out[resource..resource + 4].copy_from_slice(&SECTION_ADDRESS.to_le_bytes());
    out[resource + 4..resource + 8].copy_from_slice(&section_size.to_le_bytes());
    let table = optional + 240;
    out[table..table + 5].copy_from_slice(b".rsrc");
    out[table + 8..table + 12].copy_from_slice(&section_size.to_le_bytes());
    out[table + 12..table + 16].copy_from_slice(&SECTION_ADDRESS.to_le_bytes());
    out[table + 16..table + 20].copy_from_slice(&section_size.to_le_bytes());
    out[table + 20..table + 24]
        .copy_from_slice(&u32::try_from(SECTION_FILE_OFFSET).unwrap().to_le_bytes());
    out.extend_from_slice(&section);
    out
}
