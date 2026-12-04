use std::io::Cursor;

use rikka_png::{
    Decoder, Encoder, Error, Layout, Level, Limits, Metadata, Pixels, Samples, Text, probe,
};
use rikka_test_property::check;

use crate::support::{oracle_decode, texture};

const LAYOUTS: [Layout; 8] = [
    Layout::L8,
    Layout::La8,
    Layout::Rgb8,
    Layout::Rgba8,
    Layout::L16,
    Layout::La16,
    Layout::Rgb16,
    Layout::Rgba16,
];
const LEVELS: [Level; 3] = [Level::Fast, Level::Balanced, Level::Best];
const MAX_KEYWORD: usize = 79;

fn samples(layout: Layout, bytes: &[u8]) -> Samples {
    if layout.is_deep() {
        Samples::U16(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_ne_bytes(*pair))
                .collect(),
        )
    } else {
        Samples::U8(bytes.to_vec())
    }
}

fn is_keyword(keyword: &str) -> bool {
    (1..=MAX_KEYWORD).contains(&keyword.chars().count())
        && keyword
            .chars()
            .all(|character| matches!(u32::from(character), 0x20..=0x7E | 0xA1..=0xFF))
}

#[derive(Debug)]
struct Image {
    layout: Layout,
    level: Level,
    width: u32,
    height: u32,
    seed: u64,
    text: Vec<Text>,
    profile: Option<Vec<u8>>,
}

#[test]
fn encoded_images_decode_back_in_the_decoder_the_oracle_and_the_probe() {
    check(
        |source| Image {
            layout: source.pick(&LAYOUTS),
            level: source.pick(&LEVELS),
            width: source.int(1..=48),
            height: source.int(1..=24),
            seed: source.int(..),
            text: source.vec(0..=3, |source| Text {
                keyword: source.string(0..=12),
                text: source.string(0..=40),
            }),
            profile: source.chance(0.3).then(|| source.bytes(1..=96)),
        },
        |image| {
            let bytes = texture(
                image.width as usize * image.height as usize * image.layout.bytes_per_pixel(),
                image.seed,
            );
            let mut png = Vec::new();
            Encoder::new(image.level)
                .encode(
                    Pixels {
                        width: image.width,
                        height: image.height,
                        layout: image.layout,
                        bytes: &bytes,
                    },
                    &Metadata {
                        icc_profile: image.profile.as_deref(),
                        text: &image.text,
                    },
                    &mut png,
                )
                .expect("encodes");

            let oracle = oracle_decode(&png);
            assert_eq!(oracle.layout, image.layout);
            assert_eq!((oracle.width, oracle.height), (image.width, image.height));
            assert_eq!(oracle.samples, samples(image.layout, &bytes));

            let decoded = Decoder::new()
                .decode(&png, &Limits::UNLIMITED)
                .expect("decodes");
            assert_eq!(decoded.picture, oracle);
            assert_eq!(decoded.icc_profile, image.profile);

            let info = probe(Cursor::new(&png)).expect("probes");
            assert_eq!((info.width, info.height), (image.width, image.height));
            assert_eq!(info.layout, image.layout);
            assert!(!info.animated);
            let kept: Vec<Text> = image
                .text
                .iter()
                .map(|entry| Text {
                    keyword: entry.keyword.trim().to_owned(),
                    text: entry.text.clone(),
                })
                .filter(|entry| is_keyword(&entry.keyword))
                .collect();
            assert_eq!(info.text, kept);
        },
    );
}

#[test]
fn refuses_sizes_that_do_not_describe_the_pixels() {
    let mut out = Vec::new();
    let mut encoder = Encoder::new(Level::Fast);
    let pixels = |width, height, bytes| Pixels {
        width,
        height,
        layout: Layout::Rgba8,
        bytes,
    };

    assert!(matches!(
        encoder.encode(pixels(0, 4, &[]), &Metadata::default(), &mut out),
        Err(Error::InvalidSize { .. })
    ));
    assert!(matches!(
        encoder.encode(pixels(2, 2, &[0; 15]), &Metadata::default(), &mut out),
        Err(Error::PixelDataSize {
            len: 15,
            expected: 16
        })
    ));
}
