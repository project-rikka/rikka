use std::collections::BTreeSet;

use crate::layout::records::NOT_A_SURFACE;

#[derive(Clone, Debug, Default)]
pub(crate) struct Borders {
    pub(crate) edges: Vec<[u32; 2]>,
    pub(crate) owned: Vec<u32>,
}

impl Borders {
    pub(crate) fn of(triangles: impl Iterator<Item = Option<[u32; 3]>>) -> Borders {
        let mut met = BTreeSet::new();
        let owned = triangles
            .map(|corners| {
                let Some([a, b, c]) = corners else {
                    return NOT_A_SURFACE;
                };
                [[a, b], [b, c], [c, a]]
                    .into_iter()
                    .enumerate()
                    .filter(|(_, [from, to])| met.insert([*from.min(to), *from.max(to)]))
                    .fold(0, |sides, (side, _)| sides | 1 << side)
            })
            .collect();
        Borders {
            edges: met.into_iter().collect(),
            owned,
        }
    }
}
