use rikka_image::{ColorType, Format, Image, read};

use crate::fixtures::Bitmap;

fn texture(name: &str, bytes: &[u8]) -> Vec<[u8; 4]> {
    let image = read(bytes)
        .as_texture()
        .decode()
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    image.rgba8().as_chunks::<4>().0.to_vec()
}

fn targa(kind: u8, map: &[u8], bits: u8, descriptor: u8, texels: &[u8]) -> Vec<u8> {
    let entries = map.len() / 2;
    let mut out = vec![0, u8::from(entries > 0), kind, 0, 0, entries as u8, 0, 16];
    out.extend([0, 0, 0, 0, 2, 0, 1, 0, bits, descriptor]);
    out.extend(map);
    out.extend(texels);
    out
}

#[test]
fn targas_are_known_without_a_name_and_keep_their_alpha_bit() {
    const OPAQUE_RED: [u8; 2] = 0xFC00u16.to_le_bytes();
    const CLEAR_RED: [u8; 2] = 0x7C00u16.to_le_bytes();
    let mixed = [OPAQUE_RED, CLEAR_RED].concat();
    let unset = [CLEAR_RED, CLEAR_RED].concat();
    let cases = [
        ("32 bits", targa(2, &[], 32, 8, &[3, 2, 1, 4, 7, 6, 5, 0])),
        ("16 bits", targa(2, &[], 16, 1, &mixed)),
        ("16 bits, none set", targa(2, &[], 16, 0, &unset)),
        ("16-bit map", targa(1, &mixed, 8, 0, &[1, 0])),
        ("index past the map", targa(1, &mixed, 8, 0, &[0, 9])),
        (
            "interleaving bits",
            targa(2, &[], 24, 0xC0, &[0, 0, 9, 9, 0, 0]),
        ),
    ];
    let expected = [
        [[1, 2, 3, 4], [5, 6, 7, 0]],
        [[255, 0, 0, 255], [255, 0, 0, 0]],
        [[255, 0, 0, 255], [255, 0, 0, 255]],
        [[255, 0, 0, 0], [255, 0, 0, 255]],
        [[255, 0, 0, 255], [255, 255, 255, 255]],
        [[9, 0, 0, 255], [0, 0, 9, 255]],
    ];
    for ((name, bytes), expected) in cases.iter().zip(expected) {
        assert_eq!(texture(name, bytes), expected, "{name}");
        assert!(read(bytes).decode().is_err(), "{name} has no signature");
    }
}

#[test]
fn bitmaps_use_their_spare_byte_as_alpha_only_when_it_is_set() {
    let bitmap = |data: &'static [u8]| Bitmap {
        width: 2,
        height: 1,
        bits: 32,
        compression: 0,
        masks: &[],
        palette: &[],
        data,
    };
    let translucent = bitmap(&[3, 2, 1, 0, 6, 5, 4, 128]);
    let unused = bitmap(&[3, 2, 1, 0, 6, 5, 4, 0]);
    let seen = [[1, 2, 3, 0], [4, 5, 6, 128]];
    let opaque = [[1, 2, 3, 255], [4, 5, 6, 255]];
    assert_eq!(texture("alpha", &translucent.file()), seen);
    assert_eq!(texture("no alpha", &unused.file()), opaque);
    assert_eq!(texture("bare", &translucent.header_and_data()), seen);

    let picture = read(translucent.file()).decode().expect("a picture");
    assert_eq!(picture.color(), ColorType::Rgb8);

    let indexed = Bitmap {
        bits: 8,
        palette: &[[9, 8, 7], [1, 2, 3]],
        data: &[1, 0, 0, 0],
        ..translucent
    };
    assert_eq!(
        texture("bare indexed", &indexed.header_and_data()),
        [[1, 2, 3, 255], [9, 8, 7, 255]]
    );
}

#[test]
fn textures_are_told_apart_in_files_and_probed_as_they_decode() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let mut bitmap = Bitmap {
        width: 2,
        height: 1,
        bits: 24,
        compression: 0,
        masks: &[],
        palette: &[],
        data: &[3, 2, 1, 6, 5, 4, 0, 0],
    }
    .header_and_data();
    bitmap[..4].copy_from_slice(&108u32.to_le_bytes());
    bitmap.splice(40..40, [0; 68]);
    let clear_red = 0x7C00u16.to_le_bytes();
    let targa = targa(2, &[], 16, 1, &[clear_red, clear_red].concat());
    for (name, bytes, format, color) in [
        ("bare", bitmap, Format::Bmp, ColorType::Rgb8),
        ("targa", targa, Format::Tga, ColorType::Rgba8),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).expect("a texture file");
        let described = read(path.as_path())
            .as_texture()
            .probe()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((described.format, described.color), (format, color));
        let decoded = read(path.as_path())
            .as_texture()
            .decode()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(decoded.color(), color, "{name}");
    }
}

fn surface(width: u32, flags: u32, four_cc: [u8; 4], bits: u32, masks: [u32; 4]) -> Vec<u8> {
    let mut out = b"DDS ".to_vec();
    out.extend(124u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend(1u32.to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend([0; 56]);
    out.extend(32u32.to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend(four_cc);
    out.extend(bits.to_le_bytes());
    out.extend(masks.into_iter().flat_map(u32::to_le_bytes));
    out.extend([0; 20]);
    out
}

#[test]
fn direct_draw_surfaces_of_every_stored_form_decode() {
    let mut palette = vec![0; 1024];
    palette[4..8].copy_from_slice(&[1, 2, 3, 4]);
    let paletted = [palette, vec![1, 0]].concat();
    let shorts: Vec<u8> = [0u16, 0xFFFF, 0x8080, 0xFFFF, 0, 0, 0, 0]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let floats: Vec<u8> = [1.0f32, 0.0]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    let none = [0; 4];
    let cases: [(_, _, &[u8], _); 9] = [
        (
            "DXT1 with clear texels",
            surface(2, 0x4, *b"DXT1", 0, none),
            &[0, 0, 0, 0xF8, 0b1101, 0, 0, 0],
            [[255, 0, 0, 255], [0, 0, 0, 0]],
        ),
        (
            "A1R5G5B5",
            surface(2, 0x41, [0; 4], 16, [0x7C00, 0x3E0, 0x1F, 0x8000]),
            &[0x00, 0xFC, 0x1F, 0x00],
            [[255, 0, 0, 255], [0, 0, 255, 0]],
        ),
        (
            "R3G3B2",
            surface(2, 0x40, [0; 4], 8, [0xE0, 0x1C, 0x03, 0]),
            &[0xE0, 0x1F],
            [[255, 0, 0, 255], [0, 255, 255, 255]],
        ),
        (
            "P8",
            surface(2, 0x20, [0; 4], 8, none),
            &paletted,
            [[1, 2, 3, 4], [0, 0, 0, 0]],
        ),
        (
            "L16",
            surface(2, 0x2_0000, [0; 4], 16, [0xFFFF, 0, 0, 0]),
            &[0xFF, 0xFF, 0, 0],
            [[255, 255, 255, 255], [0, 0, 0, 255]],
        ),
        (
            "A4L4",
            surface(2, 0x2_0001, [0; 4], 8, [0x0F, 0, 0, 0xF0]),
            &[0xF0, 0x0F],
            [[0, 0, 0, 255], [255, 255, 255, 0]],
        ),
        (
            "A8",
            surface(2, 0x2, [0; 4], 8, [0, 0, 0, 0xFF]),
            &[7, 200],
            [[255, 255, 255, 7], [255, 255, 255, 200]],
        ),
        (
            "A16B16G16R16",
            surface(2, 0x4, 36u32.to_le_bytes(), 0, none),
            &shorts,
            [[0, 255, 128, 255], [0, 0, 0, 0]],
        ),
        (
            "R32F",
            surface(2, 0x4, 114u32.to_le_bytes(), 0, none),
            &floats,
            [[255, 255, 255, 255], [0, 255, 255, 255]],
        ),
    ];
    for (name, header, data, expected) in cases {
        let bytes = [header.as_slice(), data].concat();
        assert_eq!(texture(name, &bytes), expected, "{name}");
    }
}

#[test]
fn direct_draw_surfaces_of_offsets_are_centred_on_middle_gray() {
    const BUMP: u32 = 0x8_0000;
    const BUMP_LUMINANCE: u32 = 0x4_0000;
    let none = [0; 4];
    let code = |code: u32| code.to_le_bytes();
    let shorts: Vec<u8> = [i16::MAX, i16::MIN, 0, i16::MAX, 0, 0, 0, 0]
        .into_iter()
        .flat_map(i16::to_le_bytes)
        .collect();
    let tens = [0x1FFu32 | 0x201 << 10 | 0b11 << 30, 0]
        .map(u32::to_le_bytes)
        .concat();
    let fives = [0x0Fu16 | 0x11 << 5 | 0x3F << 10, 0]
        .map(u16::to_le_bytes)
        .concat();
    let cases: [(_, _, &[u8], _); 8] = [
        (
            "V8U8",
            surface(2, BUMP, [0; 4], 16, [0xFF, 0xFF00, 0, 0]),
            &[0x7F, 0x80, 0, 0x81],
            [[255, 0, 255, 255], [128, 0, 255, 255]],
        ),
        (
            "V16U16",
            surface(2, BUMP, [0; 4], 32, [0xFFFF, 0xFFFF_0000, 0, 0]),
            &shorts[..8],
            [[255, 0, 255, 255], [128, 255, 255, 255]],
        ),
        (
            "Q8W8V8U8",
            surface(2, BUMP, [0; 4], 32, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]),
            &[0x7F, 0, 0x81, 0x7F, 0, 0, 0, 0],
            [[255, 128, 0, 255], [128, 128, 128, 128]],
        ),
        (
            "A2W10V10U10",
            surface(
                2,
                BUMP | 1,
                [0; 4],
                32,
                [0x3FF0_0000, 0xF_FC00, 0x3FF, 0xC000_0000],
            ),
            &tens,
            [[255, 0, 128, 255], [128, 128, 128, 0]],
        ),
        (
            "X8L8V8U8",
            surface(2, BUMP_LUMINANCE, [0; 4], 32, [0xFF, 0xFF00, 0xFF_0000, 0]),
            &[0x7F, 0x81, 9, 0, 0, 0, 255, 0],
            [[255, 0, 255, 9], [128, 128, 255, 255]],
        ),
        (
            "L6V5U5",
            surface(2, BUMP_LUMINANCE, [0; 4], 16, [0x1F, 0x3E0, 0xFC00, 0]),
            &fives,
            [[255, 0, 255, 255], [128, 128, 255, 0]],
        ),
        (
            "Q16W16V16U16",
            surface(2, 0x4, code(110), 0, none),
            &shorts,
            [[255, 0, 128, 255], [128, 128, 128, 128]],
        ),
        (
            "CxV8U8",
            surface(2, 0x4, code(117), 0, none),
            &[0, 0, 0x7F, 0],
            [[128, 128, 255, 255], [255, 128, 128, 255]],
        ),
    ];
    for (name, header, data, expected) in cases {
        let bytes = [header.as_slice(), data].concat();
        assert_eq!(texture(name, &bytes), expected, "{name}");
    }
}

#[test]
fn direct_draw_surfaces_of_texel_pairs_share_their_colours() {
    let red = [[255, 0, 0, 255], [0, 0, 0, 255]];
    let own = [[1, 2, 3, 255], [1, 4, 3, 255]];
    let cases: [(_, [u8; 4], _); 4] = [
        (b"YUY2", [81, 128, 16, 128], [[76, 76, 76, 255], red[1]]),
        (b"UYVY", [90, 81, 240, 16], [red[0], [179, 0, 0, 255]]),
        (b"RGBG", [2, 1, 4, 3], own),
        (b"GRGB", [1, 2, 3, 4], own),
    ];
    for (four_cc, data, expected) in cases {
        let name = str::from_utf8(four_cc).expect("a readable code");
        let bytes = [surface(2, 0x4, *four_cc, 0, [0; 4]).as_slice(), &data].concat();
        assert_eq!(texture(name, &bytes), expected, "{name}");

        let odd = [surface(1, 0x4, *four_cc, 0, [0; 4]).as_slice(), &data].concat();
        assert_eq!(texture(name, &odd), expected[..1], "{name}, one texel wide");
    }
}

#[test]
fn portable_float_maps_decode_bottom_up_in_either_byte_order() {
    let rows: [f32; 2] = [0.25, 4.0];
    for (scale, bytes) in [
        ("-1.0", rows.map(f32::to_le_bytes)),
        ("1.0", rows.map(f32::to_be_bytes)),
    ] {
        let file = [
            format!("Pf\n1 2\n{scale}\n").into_bytes(),
            bytes.as_flattened().to_vec(),
        ]
        .concat();
        assert_eq!(Format::detect(&file), Some(Format::Pnm));
        let image: Image = read(&file).decode().expect("a float map");
        let samples = image.rgba32f();
        assert_eq!(
            samples[..],
            [4.0, 4.0, 4.0, 1.0, 0.25, 0.25, 0.25, 1.0],
            "scale {scale}"
        );
    }
}
