use rikka_psd::{
    ChannelId, ColorMode, ColorModeData, Compression, Depth, Document, Encoded, Layer, Plane, Rect,
    RgbaImage,
};

#[test]
fn packbits_round_trips_awkward_rows() {
    let rows: [&[u8]; 6] = [
        &[],
        &[7],
        &[1, 1],
        &[1, 2, 3, 3, 3, 3, 4, 5, 5],
        &[9; 300],
        &[
            0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        ],
    ];
    for row in rows {
        let width = row.len() as u32;
        if width == 0 {
            continue;
        }
        let plane = Plane::from_bytes(width, 1, Depth::Eight, row).unwrap();
        let encoded = Encoded::encode(&plane, Compression::Rle);
        assert_eq!(encoded.decode(width, 1, Depth::Eight).unwrap(), plane);
    }
}

#[test]
fn every_compression_round_trips_every_depth() {
    for depth in [Depth::One, Depth::Eight, Depth::Sixteen, Depth::ThirtyTwo] {
        let values: Vec<f32> = (0..37 * 11)
            .map(|index| ((index * 31) % 101) as f32 / 100.0)
            .collect();
        let plane = Plane::from_normalized(37, 11, depth, &values).unwrap();
        for compression in [
            Compression::Raw,
            Compression::Rle,
            Compression::Zip,
            Compression::ZipPredicted,
        ] {
            let encoded = Encoded::encode(&plane, compression);
            assert_eq!(
                encoded.decode(37, 11, depth).unwrap(),
                plane,
                "{depth:?} {compression:?}"
            );
        }
    }
}

fn ramp(width: u32, height: u32, seed: usize) -> Vec<f32> {
    (0..(width * height) as usize)
        .map(|index| ((index * 31 + seed * 7) % 101) as f32 / 100.0)
        .collect()
}

#[test]
fn patched_channel_equals_encoding_the_patched_plane() {
    let (width, height) = (37, 11);
    let area = Rect::from_size(5, 3, 9, 4);
    for depth in [Depth::One, Depth::Eight, Depth::Sixteen, Depth::ThirtyTwo] {
        let base = ramp(width, height, 0);
        let patch = ramp(area.width(), area.height(), 1);
        let mut whole = base.clone();
        for row in 0..area.height() as usize {
            let start = (area.top as usize + row) * width as usize + area.left as usize;
            let across = area.width() as usize;
            whole[start..start + across].copy_from_slice(&patch[row * across..(row + 1) * across]);
        }
        let base = Plane::from_normalized(width, height, depth, &base).unwrap();
        let whole = Plane::from_normalized(width, height, depth, &whole).unwrap();
        let patch = Plane::from_normalized(area.width(), area.height(), depth, &patch).unwrap();
        for compression in [
            Compression::Raw,
            Compression::Rle,
            Compression::Zip,
            Compression::ZipPredicted,
        ] {
            let patched = Encoded::encode(&base, compression)
                .patched(width, height, depth, area, &patch)
                .unwrap();
            assert_eq!(
                patched,
                Encoded::encode(&whole, compression),
                "{depth:?} {compression:?}"
            );
        }
    }
}

#[test]
fn patched_layer_equals_rewriting_it_whole() {
    let document = Document::new(6, 5, Depth::Eight, ColorMode::Rgb);
    let pixel = |x: u32, y: u32, seed: u32| {
        let value = |shift: u32| ((x * 5 + y * 3 + seed + shift) % 7) as f32 / 6.0;
        [value(0), value(1), value(2), value(3)]
    };
    let image = |seed: u32| RgbaImage {
        width: 6,
        height: 5,
        pixels: (0..5)
            .flat_map(|y| (0..6).map(move |x| (x, y)))
            .map(|(x, y)| pixel(x, y, seed))
            .collect(),
        linear: false,
    };
    let area = Rect::from_size(1, 2, 3, 2);
    let patch = RgbaImage {
        width: 3,
        height: 2,
        pixels: (2..4)
            .flat_map(|y| (1..4).map(move |x| (x, y)))
            .map(|(x, y)| pixel(x, y, 1))
            .collect(),
        linear: false,
    };
    let mut expected_image = image(0);
    for y in 2..4 {
        for x in 1..4 {
            expected_image.pixels[(y * 6 + x) as usize] = pixel(x, y, 1);
        }
    }
    let mut patched = Layer::new("paint");
    document
        .set_layer_rgba(&mut patched, 0, 0, &image(0), Compression::Rle)
        .unwrap();
    document
        .patch_layer_rgba(&mut patched, area, &patch)
        .unwrap();
    let mut whole = Layer::new("paint");
    document
        .set_layer_rgba(&mut whole, 0, 0, &expected_image, Compression::Rle)
        .unwrap();

    assert_eq!(patched.channels, whole.channels);
    assert!(patched.channel(ChannelId::Transparency).is_some());
    assert!(
        document
            .patch_layer_rgba(&mut patched, Rect::from_size(4, 4, 3, 2), &patch)
            .is_err()
    );
}

fn rows_read_like_decoding(encoded: &Encoded, width: u32, height: u32, depth: Depth) {
    let whole = encoded.decode(width, height, depth);
    let rows = encoded.rows(width, height, depth);
    match (whole, rows) {
        (Err(whole), Err(rows)) => assert_eq!(whole.to_string(), rows.to_string()),
        (Ok(plane), Ok(rows)) => {
            for band in [0..height, 0..1, 2..5, height - 1..height + 3] {
                let mut read = vec![f32::NAN; band.len() * width as usize];
                rows.normalized_into(band.clone(), &mut read);
                let expected = plane.normalized_rows(band.clone());
                let read = &read[..expected.len()];
                assert!(
                    read.iter()
                        .map(|value| value.to_bits())
                        .eq(expected.iter().map(|value| value.to_bits())),
                    "rows {band:?} differ"
                );
            }
        }
        (whole, rows) => panic!("decoding gave {whole:?} but rows gave {:?}", rows.err()),
    }
}

#[test]
fn channel_rows_read_exactly_what_decoding_gives() {
    let (width, height) = (37, 11);
    for depth in [Depth::One, Depth::Eight, Depth::Sixteen, Depth::ThirtyTwo] {
        let values: Vec<f32> = (0..width * height)
            .map(|index| ((index * 31) % 101) as f32 / 100.0)
            .collect();
        let plane = Plane::from_normalized(width, height, depth, &values).unwrap();
        for compression in [
            Compression::Raw,
            Compression::Rle,
            Compression::Zip,
            Compression::ZipPredicted,
        ] {
            let encoded = Encoded::encode(&plane, compression);
            rows_read_like_decoding(&encoded, width, height, depth);
        }
        let Encoded::Rle { rows, packed } = Encoded::encode(&plane, Compression::Rle) else {
            unreachable!("an RLE encoding");
        };
        let damaged = [
            Encoded::Raw(Plane::to_bytes(&plane)[..50].into()),
            Encoded::Rle {
                rows: rows[..height as usize - 1].into(),
                packed: packed.clone(),
            },
            Encoded::Rle {
                rows: rows[..3].into(),
                packed: packed.clone(),
            },
            Encoded::Rle {
                rows: rows.clone(),
                packed: packed[..packed.len() * 3 / 4].into(),
            },
        ];
        for encoded in &damaged {
            rows_read_like_decoding(encoded, width, height, depth);
        }
    }
}

#[test]
fn indexed_and_bitmap_composites_decode() {
    let mut indexed = Document::new(2, 1, Depth::Eight, ColorMode::Indexed);
    let mut palette = vec![[0u8; 3]; 256];
    palette[1] = [10, 20, 30];
    indexed.color_mode_data = ColorModeData::Palette(palette);
    indexed
        .set_composite(
            &[Plane::from_bytes(2, 1, Depth::Eight, &[1, 0]).unwrap()],
            Compression::Rle,
        )
        .unwrap();
    let read = Document::read(&indexed.to_bytes().unwrap()).unwrap();
    assert_eq!(
        read.composite_rgba().unwrap().to_rgba8(),
        vec![10, 20, 30, 255, 0, 0, 0, 255]
    );

    let mut bitmap = Document::new(10, 1, Depth::One, ColorMode::Bitmap);
    bitmap
        .set_composite(
            &[Plane::from_bytes(10, 1, Depth::One, &[0b1000_0000, 0b0100_0000]).unwrap()],
            Compression::Raw,
        )
        .unwrap();
    let rgba = Document::read(&bitmap.to_bytes().unwrap())
        .unwrap()
        .composite_rgba()
        .unwrap()
        .to_rgba8();
    assert_eq!(rgba[0], 0);
    assert_eq!(rgba[4], 255);
    assert_eq!(rgba[9 * 4], 0);
}
