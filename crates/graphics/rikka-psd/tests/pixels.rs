use rikka_psd::{ColorMode, ColorModeData, Compression, Depth, Document, Encoded, Plane};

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
