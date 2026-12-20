use rikka_compositor_geometry::{Buffer, Rect, Size};
use rikka_compositor_pixels::{
    Channels, Error, Readout, area_to_rgba, damaged_rects, write_deep_rows, write_rows,
};
use rikka_compositor_types::Fourcc;

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect<i32, Buffer> {
    Rect::new((x, y).into(), (w, h).into())
}

fn one(format: Fourcc, texel: &[u8]) -> Vec<u8> {
    area_to_rgba(texel, format, texel.len(), rect(0, 0, 1, 1)).expect("one whole texel")
}

fn ten(red: u32, green: u32, blue: u32, alpha: u32) -> [u8; 4] {
    (red | green << 10 | blue << 20 | alpha << 30).to_le_bytes()
}

fn halves(channels: [u16; 4]) -> Vec<u8> {
    channels.into_iter().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn texels_become_rgba() {
    const ONE: u16 = 0x3c00;
    const HALF: u16 = 0x3800;
    const THIRD: u16 = 0x3555;
    const TWO: u16 = 0x4000;
    const MINUS_ONE: u16 = 0xbc00;
    const TINY: u16 = 0x0001;
    let cases: [(Fourcc, Vec<u8>, [u8; 4]); 12] = [
        (Fourcc::ABGR8888, vec![10, 20, 30, 40], [10, 20, 30, 40]),
        (Fourcc::XBGR8888, vec![10, 20, 30, 40], [10, 20, 30, 255]),
        (Fourcc::ARGB8888, vec![30, 20, 10, 40], [10, 20, 30, 40]),
        (Fourcc::XRGB8888, vec![30, 20, 10, 0], [10, 20, 30, 255]),
        (
            Fourcc::ABGR2101010,
            ten(1023, 512, 0, 2).to_vec(),
            [255, 128, 0, 170],
        ),
        (
            Fourcc::XBGR2101010,
            ten(1023, 512, 0, 0).to_vec(),
            [255, 128, 0, 255],
        ),
        (
            Fourcc::ARGB2101010,
            ten(0, 512, 1023, 3).to_vec(),
            [255, 128, 0, 255],
        ),
        (
            Fourcc::XRGB2101010,
            ten(4, 0, 1023, 0).to_vec(),
            [255, 0, 1, 255],
        ),
        (
            Fourcc::ABGR16161616F,
            halves([ONE, HALF, THIRD, 0]),
            [255, 128, 85, 0],
        ),
        (
            Fourcc::ABGR16161616F,
            halves([TWO, MINUS_ONE, TINY, ONE]),
            [255, 0, 0, 255],
        ),
        (
            Fourcc::XBGR16161616F,
            halves([0, ONE, 0, 0]),
            [0, 255, 0, 255],
        ),
        (
            Fourcc::RGB565,
            0xfc00_u16.to_le_bytes().to_vec(),
            [255, 130, 0, 255],
        ),
    ];
    for (format, texel, rgba) in cases {
        assert_eq!(one(format, &texel), rgba, "{format:?} {texel:?}");
    }
}

#[test]
fn wide_rows_match_single_texels() {
    let every_word = || (0..=u16::MAX).map(|word| word.wrapping_mul(40503));
    let bytes: Vec<u8> = (0..4099u32)
        .flat_map(|step| (step.wrapping_mul(2_654_435_761)).to_le_bytes())
        .collect();
    let tens: Vec<u8> = (0..1027u32)
        .flat_map(|step| ten(step % 1024, 1023 - step % 1024, step * 7 % 1024, step % 4))
        .collect();
    let halves: Vec<u8> = every_word()
        .flat_map(|word| [word, word.rotate_left(5), !word, word.rotate_right(3)])
        .flat_map(u16::to_le_bytes)
        .collect();
    let shorts: Vec<u8> = every_word().flat_map(u16::to_le_bytes).collect();
    let cases: [(Fourcc, &[u8], usize); 11] = [
        (Fourcc::ABGR8888, &bytes, 4),
        (Fourcc::XBGR8888, &bytes, 4),
        (Fourcc::ARGB8888, &bytes, 4),
        (Fourcc::XRGB8888, &bytes, 4),
        (Fourcc::ABGR2101010, &tens, 4),
        (Fourcc::XBGR2101010, &tens, 4),
        (Fourcc::ARGB2101010, &tens, 4),
        (Fourcc::XRGB2101010, &tens, 4),
        (Fourcc::ABGR16161616F, &halves, 8),
        (Fourcc::XBGR16161616F, &halves, 8),
        (Fourcc::RGB565, &shorts, 2),
    ];
    for (format, row, texel_bytes) in cases {
        let width = (row.len() / texel_bytes) as i32;
        let converted =
            area_to_rgba(row, format, row.len(), rect(0, 0, width, 1)).expect("whole row");
        let expected: Vec<u8> = row
            .chunks_exact(texel_bytes)
            .flat_map(|texel| one(format, texel))
            .collect();
        assert!(converted == expected, "{format:?}");
    }
}

#[test]
fn areas_read_through_the_stride() {
    let stride = 20;
    let mut pixels = vec![0u8; stride * 3];
    for (y, x) in [(1usize, 2usize), (1, 3), (2, 2), (2, 3)] {
        let at = y * stride + x * 4;
        pixels[at..at + 4].copy_from_slice(&[x as u8, y as u8, 7, 9]);
    }
    assert_eq!(
        area_to_rgba(&pixels, Fourcc::ARGB8888, stride, rect(2, 1, 2, 2)),
        Ok(vec![7, 1, 2, 9, 7, 1, 3, 9, 7, 2, 2, 9, 7, 2, 3, 9])
    );
    for refused in [rect(4, 0, 2, 1), rect(0, 2, 1, 2), rect(-1, 0, 1, 1)] {
        assert_eq!(
            area_to_rgba(&pixels, Fourcc::ARGB8888, stride, refused),
            Err(Error::OutOfBounds),
            "{refused:?}"
        );
    }
}

#[test]
fn damage_stays_sparse_until_it_covers_most_of_its_bounds() {
    let size = Size::from((1000, 1000));
    let mut rects = Vec::new();

    damaged_rects(
        [rect(0, 0, 10, 10), rect(900, 900, 10, 10)],
        size,
        &mut rects,
    );
    assert_eq!(rects, vec![rect(0, 0, 10, 10), rect(900, 900, 10, 10)]);

    damaged_rects(
        [
            rect(0, 0, 10, 10),
            rect(5, 5, 10, 10),
            rect(990, 990, 50, 50),
        ],
        size,
        &mut rects,
    );
    rects.sort_by_key(|rect| rect.loc.x);
    assert_eq!(rects, vec![rect(0, 0, 15, 15), rect(990, 990, 10, 10)]);

    damaged_rects(
        [rect(0, 0, 100, 80), rect(0, 80, 100, 20)],
        size,
        &mut rects,
    );
    assert_eq!(rects, vec![rect(0, 0, 100, 100)]);

    let scattered = (0..17).map(|step| rect(step * 50, step * 50, 4, 4));
    damaged_rects(scattered, size, &mut rects);
    assert_eq!(rects, vec![rect(0, 0, 804, 804)]);

    damaged_rects([rect(2000, 0, 5, 5)], size, &mut rects);
    assert!(rects.is_empty());
}

fn expected_texel(format: Fourcc, read: Channels, texel: [u8; 4]) -> [u8; 4] {
    let [red, green, blue, alpha] = match read {
        Channels::Rgba => texel,
        Channels::Bgra => [texel[2], texel[1], texel[0], texel[3]],
    };
    match format {
        Fourcc::ABGR8888 => [red, green, blue, alpha],
        Fourcc::XBGR8888 => [red, green, blue, u8::MAX],
        Fourcc::ARGB8888 => [blue, green, red, alpha],
        Fourcc::XRGB8888 => [blue, green, red, u8::MAX],
        _ => unreachable!("only 8-bit formats are written"),
    }
}

#[test]
fn rows_match_texel_by_texel_conversion_for_every_format() {
    const SENTINEL: u8 = 0xee;
    let (width, height, stride) = (9usize, 4usize, 9 * 4 + 12);
    let read: Vec<u8> = (0..width * height * 4)
        .map(|at| (at * 97 % 251) as u8)
        .collect();
    let areas = [rect(1, 0, 5, 2), rect(7, 2, 2, 2), rect(0, 3, 1, 1)];
    let written = |x: usize, y: usize| {
        areas.iter().any(|area| {
            (area.loc.x as usize..(area.loc.x + area.size.w) as usize).contains(&x)
                && (area.loc.y as usize..(area.loc.y + area.size.h) as usize).contains(&y)
        })
    };
    for format in [
        Fourcc::ABGR8888,
        Fourcc::XBGR8888,
        Fourcc::ARGB8888,
        Fourcc::XRGB8888,
    ] {
        for channels in [Channels::Rgba, Channels::Bgra] {
            let mut into = vec![SENTINEL; stride * height];
            let readout = Readout {
                pixels: &read,
                channels,
            };
            assert!(write_rows(
                &mut into,
                format,
                stride,
                (width, height),
                readout,
                areas
            ));
            for y in 0..height {
                for x in 0..width {
                    let at = y * stride + x * 4;
                    let from = y * width * 4 + x * 4;
                    let texel: [u8; 4] = read[from..from + 4].try_into().expect("a texel");
                    let expected = match written(x, y) {
                        true => expected_texel(format, channels, texel),
                        false => [SENTINEL; 4],
                    };
                    assert_eq!(
                        into[at..at + 4],
                        expected,
                        "{format:?} {channels:?} at {x},{y}"
                    );
                }
                assert_eq!(
                    into[y * stride + width * 4..(y + 1) * stride],
                    [SENTINEL; 12],
                    "{format:?} {channels:?} row {y} padding"
                );
            }
        }
    }
}

#[test]
fn channels_name_the_byte_order_of_eight_bit_formats() {
    let cases = [
        (Fourcc::ABGR8888, Some(Channels::Rgba)),
        (Fourcc::XBGR8888, Some(Channels::Rgba)),
        (Fourcc::ARGB8888, Some(Channels::Bgra)),
        (Fourcc::XRGB8888, Some(Channels::Bgra)),
        (Fourcc::XRGB2101010, None),
        (Fourcc::RGB565, None),
    ];
    for (format, channels) in cases {
        assert_eq!(Channels::of(format), channels, "{format:?}");
    }
}

#[test]
fn rows_are_written_in_the_buffer_format() {
    let rgba_bytes: Vec<u8> = (0..2 * 2 * 4).map(|byte| byte as u8).collect();
    let rgba_read = Readout {
        pixels: &rgba_bytes,
        channels: Channels::Rgba,
    };
    let whole = [rect(0, 0, 2, 2)];
    let stride = 12;

    let mut swapped = vec![0xee; stride * 2];
    assert!(write_rows(
        &mut swapped,
        Fourcc::ARGB8888,
        stride,
        (2, 2),
        rgba_read,
        whole
    ));
    assert_eq!(swapped[..8], [2, 1, 0, 3, 6, 5, 4, 7]);
    assert_eq!(swapped[8..12], [0xee; 4]);
    assert_eq!(swapped[12..20], [10, 9, 8, 11, 14, 13, 12, 15]);

    let mut opaque = vec![0; stride * 2];
    assert!(write_rows(
        &mut opaque,
        Fourcc::XBGR8888,
        stride,
        (2, 2),
        rgba_read,
        whole
    ));
    assert_eq!(opaque[..8], [0, 1, 2, 255, 4, 5, 6, 255]);

    let mut partly = vec![0xee; stride * 2];
    let corner = [rect(1, 1, 5, 5), rect(-3, -3, 1, 1)];
    assert!(write_rows(
        &mut partly,
        Fourcc::ABGR8888,
        stride,
        (2, 2),
        rgba_read,
        corner
    ));
    assert_eq!(partly[..16], [0xee; 16]);
    assert_eq!(partly[16..20], [12, 13, 14, 15]);

    let mut short = vec![0; stride];
    assert!(!write_rows(
        &mut short,
        Fourcc::ABGR8888,
        stride,
        (2, 2),
        rgba_read,
        whole
    ));
    assert!(!write_rows(
        &mut partly,
        Fourcc::RGB565,
        stride,
        (2, 2),
        rgba_read,
        whole
    ));
}

#[test]
fn ten_bit_rows_are_written_in_the_buffer_format() {
    let word: u32 = 0b01 << 30 | 0x155 << 20 | 0x2aa << 10 | 0x3f0;
    let read = word.to_le_bytes();
    let cases = [
        (Fourcc::ABGR2101010, word),
        (
            Fourcc::XBGR2101010,
            0b11 << 30 | 0x155 << 20 | 0x2aa << 10 | 0x3f0,
        ),
        (
            Fourcc::ARGB2101010,
            0b01 << 30 | 0x3f0 << 20 | 0x2aa << 10 | 0x155,
        ),
        (
            Fourcc::XRGB2101010,
            0b11 << 30 | 0x3f0 << 20 | 0x2aa << 10 | 0x155,
        ),
    ];
    for (format, expected) in cases {
        let mut into = [0u8; 4];
        assert!(write_deep_rows(
            &mut into,
            format,
            4,
            (1, 1),
            &read,
            [rect(0, 0, 1, 1)]
        ));
        assert_eq!(u32::from_le_bytes(into), expected, "{format:?}");
    }
    let mut into = [0u8; 4];
    assert!(!write_deep_rows(
        &mut into,
        Fourcc::XRGB8888,
        4,
        (1, 1),
        &read,
        [rect(0, 0, 1, 1)]
    ));
}
