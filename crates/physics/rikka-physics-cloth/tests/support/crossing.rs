use std::collections::BTreeSet;

use glam::Vec3;

pub(crate) fn crossing(p: Vec3, q: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let n = (b - a).cross(c - a);
    let (dp, dq) = ((p - a).dot(n), (q - a).dot(n));
    if dp * dq >= 0.0 {
        return false;
    }
    let hit = p + (q - p) * (dp / (dp - dq));
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(from, to)| (*to - *from).cross(hit - *from).dot(n) > 0.0)
}

pub(crate) struct Surface<'a> {
    pub(crate) points: &'a [Vec3],
    pub(crate) triangles: &'a [[u32; 3]],
}

impl Surface<'_> {
    fn edges(&self) -> BTreeSet<[u32; 2]> {
        self.triangles
            .iter()
            .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
            .map(|[from, to]| [from.min(to), from.max(to)])
            .collect()
    }

    pub(crate) fn crossings_with_itself(&self) -> usize {
        self.pierced_by(self, |edge, triangle| {
            !edge.iter().any(|end| triangle.contains(end))
        })
    }

    pub(crate) fn crossings_with(&self, other: &Surface<'_>) -> usize {
        self.pierced_by(other, |_, _| true) + other.pierced_by(self, |_, _| true)
    }

    fn pierced_by(
        &self,
        other: &Surface<'_>,
        counts: impl Fn(&[u32; 2], &[u32; 3]) -> bool,
    ) -> usize {
        other
            .edges()
            .iter()
            .map(|edge| {
                let [p, q] = edge.map(|end| other.points[end as usize]);
                self.triangles
                    .iter()
                    .filter(|triangle| counts(edge, triangle))
                    .filter(|triangle| {
                        crossing(p, q, triangle.map(|corner| self.points[corner as usize]))
                    })
                    .count()
            })
            .sum()
    }
}
