use rikka_png::{Decoder, Limits};
use rikka_test_property::{Source, check};

use crate::support::{assemble, header, oracle_decode, texture, to_rgba8, zlib};

const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

const COLORS: [(u8, usize, &[u8]); 5] = [
    (0, 1, &[1, 2, 4, 8, 16]),
    (2, 3, &[8, 16]),
    (3, 1, &[1, 2, 4, 8]),
    (4, 2, &[8, 16]),
    (6, 4, &[8, 16]),
];
const FILTERS: u8 = 5;

#[derive(Debug)]
struct Case {
    color: u8,
    depth: u8,
    channels: usize,
    keyed: bool,
    interlaced: bool,
    width: usize,
    height: usize,
    seed: u64,
}

impl Case {
    fn generate(source: &mut Source) -> Case {
        let (color, channels, depths) = source.pick(&COLORS);
        Case {
            color,
            depth: source.pick(depths),
            channels,
            keyed: !matches!(color, 4 | 6) && source.bool(),
            interlaced: source.bool(),
            width: source.int(1..=40),
            height: source.int(1..=24),
            seed: source.int(..),
        }
    }
}

fn filtered(scanline: &[u8], previous: &[u8], stride: usize, filter: u8) -> Vec<u8> {
    let at = |line: &[u8], index: usize| index.checked_sub(stride).map_or(0, |index| line[index]);
    let mut out = vec![filter];
    for (index, &value) in scanline.iter().enumerate() {
        let left = i16::from(at(scanline, index));
        let up = i16::from(previous[index]);
        let up_left = i16::from(at(previous, index));
        let predicted = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => (left + up) / 2,
            _ => {
                let estimate = left + up - up_left;
                let distances = [
                    (estimate - left).abs(),
                    (estimate - up).abs(),
                    (estimate - up_left).abs(),
                ];
                if distances[0] <= distances[1] && distances[0] <= distances[2] {
                    left
                } else if distances[1] <= distances[2] {
                    up
                } else {
                    up_left
                }
            }
        };
        out.push(value.wrapping_sub(predicted as u8));
    }
    out
}

fn encode(case: &Case) -> Vec<u8> {
    let Case {
        width,
        height,
        interlaced,
        seed,
        ..
    } = *case;
    let bits = case.channels * usize::from(case.depth);
    let stride = (bits / 8).max(1);
    let passes: &[(usize, usize, usize, usize)] = if interlaced { &ADAM7 } else { &[(0, 0, 1, 1)] };
    let mut raw = Vec::new();
    let mut filters = Source::from_seed(seed);
    for (pass, &(x0, y0, dx, dy)) in passes.iter().enumerate() {
        if x0 >= width || y0 >= height {
            continue;
        }
        let columns = (width - x0).div_ceil(dx);
        let rows = (height - y0).div_ceil(dy);
        let row_bytes = (columns * bits).div_ceil(8);
        let mut previous = vec![0u8; row_bytes];
        for row in 0..rows {
            let mut scanline = texture(row_bytes, seed.wrapping_add((pass * 1000 + row) as u64));
            if case.color == 3 && case.depth == 8 {
                for index in &mut scanline {
                    *index %= 16;
                }
            }
            let filter = filters.int(0..FILTERS);
            raw.extend(filtered(&scanline, &previous, stride, filter));
            previous = scanline;
        }
    }
    let mut chunks = vec![(
        b"IHDR",
        header(
            width as u32,
            height as u32,
            case.depth,
            case.color,
            u8::from(interlaced),
        ),
    )];
    if case.color == 3 {
        chunks.push((b"PLTE", texture(16 * 3, seed ^ 77)));
    }
    if case.keyed {
        chunks.push((
            b"tRNS",
            match case.color {
                0 => vec![0, 1],
                2 => vec![0, 3, 0, 4, 0, 5],
                _ => texture(9, seed ^ 99),
            },
        ));
    }
    chunks.push((b"IDAT", zlib(&raw)));
    chunks.push((b"IEND", Vec::new()));
    assemble(&chunks)
}

#[test]
fn every_color_type_depth_filter_and_interlace_matches_the_oracle() {
    check(Case::generate, |case| {
        let png = encode(&case);
        let expected = oracle_decode(&png);
        let mut decoder = Decoder::new();

        let decoded = decoder.decode(&png, &Limits::UNLIMITED).expect("decodes");
        assert_eq!(decoded.picture, expected);

        let mut rgba = Vec::new();
        let size = decoder
            .rgba8(&png, &Limits::UNLIMITED, &mut rgba)
            .expect("decodes");
        assert_eq!(size, (case.width as u32, case.height as u32));
        assert_eq!(rgba, to_rgba8(&expected));
    });
}
