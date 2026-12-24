use std::collections::VecDeque;

const REACH: u32 = 16;
const NOWHERE: u32 = u32::MAX;

/// The gaps between charts, and which painted texel every texel near one shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Margin {
    sources: Vec<u32>,
}

impl Margin {
    pub(crate) fn new(places: &[u32], size: u32) -> Margin {
        let count = size as usize * size as usize;
        let mut sources = vec![NOWHERE; count];
        let mut waiting: VecDeque<(u32, u32)> = VecDeque::with_capacity(places.len());
        for &place in places {
            sources[place as usize] = place;
            waiting.push_back((place, 0));
        }
        while let Some((place, distance)) = waiting.pop_front() {
            if distance == REACH {
                continue;
            }
            let (x, y) = (place % size, place / size);
            let around = [
                (x > 0).then(|| place - 1),
                (x + 1 < size).then(|| place + 1),
                (y > 0).then(|| place - size),
                (y + 1 < size).then(|| place + size),
            ];
            for next in around.into_iter().flatten() {
                if sources[next as usize] == NOWHERE {
                    sources[next as usize] = sources[place as usize];
                    waiting.push_back((next, distance + 1));
                }
            }
        }
        Margin { sources }
    }

    /// How far a painted texel shows beyond itself.
    pub(crate) const fn reach() -> u32 {
        REACH
    }

    /// The painted texel a place shows.
    pub(crate) fn source(&self, place: u32) -> Option<u32> {
        let source = self.sources[place as usize];
        (source != NOWHERE).then_some(source)
    }

    /// Carries colors over the gaps in some places.
    pub(crate) fn refresh(&self, pixels: &mut [[u8; 4]], places: impl Iterator<Item = u32>) {
        for place in places {
            if let Some(source) = self.source(place) {
                pixels[place as usize] = pixels[source as usize];
            }
        }
    }

    /// Carries the color of the nearest painted texel over the gaps, and `far` farther away.
    pub(crate) fn fill(&self, pixels: &mut [[u8; 4]], far: [u8; 4]) {
        for (place, source) in self.sources.iter().enumerate() {
            pixels[place] = match *source {
                NOWHERE => far,
                source => pixels[source as usize],
            };
        }
    }
}

/// The mean color of the painted texels.
pub(crate) fn mean(pixels: &[[u8; 4]], places: &[u32]) -> [u8; 4] {
    let mut sums = [0u64; 4];
    for &place in places {
        for (sum, value) in sums.iter_mut().zip(pixels[place as usize]) {
            *sum += u64::from(value);
        }
    }
    let count = places.len().max(1) as u64;
    sums.map(|sum| (sum / count) as u8)
}
