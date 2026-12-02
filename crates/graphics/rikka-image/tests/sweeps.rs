use rikka_image::{ColorType, Format, read};

use crate::gradient::gradient;

const IN_HOUSE: [Format; 9] = [
    Format::Png,
    Format::Gif,
    Format::Bmp,
    Format::Ico,
    Format::Tga,
    Format::Qoi,
    Format::Pnm,
    Format::Farbfeld,
    Format::Hdr,
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, bound: usize) -> usize {
        self.next() as usize % bound
    }
}

fn surface() -> Vec<u8> {
    let mut bytes = b"DDS ".to_vec();
    bytes.extend_from_slice(&124u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&7u32.to_le_bytes());
    bytes.extend_from_slice(&9u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 56]);
    bytes.extend_from_slice(&32u32.to_le_bytes());
    bytes.extend_from_slice(&4u32.to_le_bytes());
    bytes.extend_from_slice(b"DXT5");
    bytes.extend_from_slice(&[0; 40]);
    bytes.extend((0..6 * 16).map(|index| (index * 37 % 251) as u8));
    bytes
}

fn samples() -> Vec<(Format, Vec<u8>)> {
    let source = gradient(9, 7);
    let mut samples: Vec<(Format, Vec<u8>)> = IN_HOUSE
        .into_iter()
        .map(|format| (format, source.encode(format).expect("encodes")))
        .collect();
    samples.push((Format::Dds, surface()));
    samples.push((
        Format::Bmp,
        gradient(9, 7)
            .convert(ColorType::L8)
            .encode(Format::Bmp)
            .expect("encodes"),
    ));
    let plain: Vec<String> = (0..6 * 5 * 3).map(|sample| sample.to_string()).collect();
    samples.push((
        Format::Pnm,
        format!("P3\n6 5\n255\n{}\n", plain.join(" ")).into_bytes(),
    ));
    samples
}

#[test]
fn truncated_files_never_panic_and_never_change_size() {
    for (format, bytes) in samples() {
        let whole = read(&bytes).format(format).decode().expect("decodes");
        for cut in 0..bytes.len() {
            let part = &bytes[..cut];
            if let Ok(image) = read(part).format(format).decode() {
                assert_eq!(image.dimensions(), whole.dimensions(), "{format} cut {cut}");
            }
            let _ = read(part).format(format).probe();
            let _ = read(part).format(format).animation();
            let _ = read(part).decode();
        }
    }
}

#[test]
fn corrupted_files_never_panic_or_outgrow_the_limits() {
    let mut random = Random(77);
    for (format, bytes) in samples() {
        for _ in 0..600 {
            let mut damaged = bytes.clone();
            for _ in 0..1 + random.below(4) {
                let at = random.below(damaged.len());
                damaged[at] = random.next() as u8;
            }
            let request = || {
                read(&damaged)
                    .format(format)
                    .max_alloc(1 << 20)
                    .max_dimensions(1024, 1024)
            };
            if let Ok(image) = request().decode() {
                assert!(image.as_bytes().len() <= 1 << 20, "{format}");
                assert!(image.width() <= 1024 && image.height() <= 1024, "{format}");
            }
            if let Ok(animation) = request().animation() {
                let total: usize = animation
                    .frames()
                    .iter()
                    .map(|frame| frame.image().as_bytes().len())
                    .sum();
                assert!(total <= 1 << 20, "{format}");
            }
            let _ = request().probe();
        }
    }
}
