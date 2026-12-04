use rikka_deflate::Level;
use rikka_test_property::Source;

pub(crate) const LEVELS: [Level; 3] = [Level::Fast, Level::Balanced, Level::Best];

const WORDS: [&str; 12] = [
    "window",
    "surface",
    "buffer",
    "frame",
    "the",
    "of",
    "compositor",
    "pixel",
    "and",
    "damage",
    "commit",
    "a",
];

#[derive(Clone, Copy, Debug)]
pub(crate) enum Segment {
    Noise { len: usize, seed: u64 },
    Run { byte: u8, len: usize },
    Copy { distance: usize, len: usize },
    Words { count: usize, seed: u64 },
}

pub(crate) fn segments(source: &mut Source, count: usize, longest: usize) -> Vec<Segment> {
    source.vec(0..=count, |source| match source.below(4) {
        0 => Segment::Noise {
            len: source.int(1..=longest),
            seed: source.int(..),
        },
        1 => Segment::Run {
            byte: source.int(..),
            len: source.int(1..=longest * 4),
        },
        2 => Segment::Copy {
            distance: source.int(1..=32_768),
            len: source.int(3..=longest),
        },
        _ => Segment::Words {
            count: source.int(1..=longest / 4),
            seed: source.int(..),
        },
    })
}

pub(crate) fn build(segments: &[Segment]) -> Vec<u8> {
    let mut data = Vec::new();
    for &segment in segments {
        match segment {
            Segment::Noise { len, seed } => {
                let mut noise = Source::from_seed(seed);
                data.extend((0..len).map(|_| noise.int::<u8>(..)));
            }
            Segment::Run { byte, len } => data.resize(data.len() + len, byte),
            Segment::Copy { distance, len } if !data.is_empty() => {
                let start = data.len() - distance.min(data.len());
                for offset in 0..len {
                    data.push(data[start + offset]);
                }
            }
            Segment::Copy { .. } => {}
            Segment::Words { count, seed } => {
                let mut words = Source::from_seed(seed);
                for _ in 0..count {
                    data.extend_from_slice(words.pick(&WORDS).as_bytes());
                    data.push(if words.chance(0.1) { b'\n' } else { b' ' });
                }
            }
        }
    }
    data
}
