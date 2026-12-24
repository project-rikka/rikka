use rikka_png::{Encoder, Layout, Level, Metadata, Pixels};

pub(crate) const SHARED_TOONS: usize = 10;

type Run = (usize, [u8; 3]);

const WHITE: [u8; 3] = [255; 3];
const RAMPS: [&[Run]; SHARED_TOONS] = [
    &[(16, WHITE), (16, [205, 205, 205])],
    &[(16, WHITE), (16, [245, 225, 225])],
    &[(16, WHITE), (16, [154, 154, 154])],
    &[(16, WHITE), (16, [248, 239, 235])],
    &[
        (18, WHITE),
        (1, [255, 254, 254]),
        (1, [255, 252, 251]),
        (1, [255, 248, 246]),
        (1, [255, 244, 240]),
        (1, [255, 240, 234]),
        (1, [255, 236, 229]),
        (1, [255, 232, 223]),
        (1, [255, 231, 222]),
        (2, [255, 231, 221]),
        (1, [255, 230, 221]),
        (2, [255, 231, 221]),
        (1, [254, 231, 222]),
    ],
    &[
        (8, [255, 237, 97]),
        (1, [255, 239, 116]),
        (1, [255, 252, 225]),
        (1, [255, 247, 181]),
        (1, [255, 238, 104]),
        (10, [255, 237, 97]),
        (1, [250, 231, 88]),
        (1, [225, 205, 50]),
        (1, [201, 178, 12]),
        (1, [196, 173, 4]),
        (6, [195, 172, 3]),
    ],
    &[(32, WHITE)],
    &[(32, WHITE)],
    &[(32, WHITE)],
    &[(32, WHITE)],
];

pub(crate) fn name(index: usize) -> String {
    format!("toon{:02}.png", index + 1)
}

pub(crate) fn shadow(index: usize) -> Option<[u8; 3]> {
    let (_, color) = RAMPS.get(index)?.last()?;
    Some(*color)
}

pub(crate) fn picture(index: usize) -> Option<Vec<u8>> {
    let rows: Vec<[u8; 3]> = RAMPS
        .get(index)?
        .iter()
        .flat_map(|(count, color)| std::iter::repeat_n(*color, *count))
        .collect();
    let mut bytes = Vec::new();
    Encoder::new(Level::Best)
        .encode(
            Pixels {
                width: 1,
                height: rows.len() as u32,
                layout: Layout::Rgb8,
                bytes: rows.as_flattened(),
            },
            &Metadata::default(),
            &mut bytes,
        )
        .expect("a ramp of whole rows encodes");
    Some(bytes)
}
