use glam::Vec2;
use rikka_polymesh::Polymesh;

use crate::arrange::{density, middle};
use crate::charts::Chart;
use crate::flatten::Pins;
use crate::pack::{Packing, pack};
use crate::seams::unfold;

/// How [`lay_out`] goes about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laying {
    /// Cuts further where faces do not lie well.
    pub may_cut: bool,
    pub packing: Packing,
}

/// Lays the listed faces of a map with one place per corner out anew, parted along `cuts`, which
/// tell afterwards what was cut besides. Corners `held` marks stay where they are. All charts
/// are packed when nothing else is in the map; otherwise each stays about where it was.
pub fn lay_out(
    mesh: &Polymesh,
    faces: &[u32],
    cuts: &mut [bool],
    uvs: &mut [Vec2],
    held: Option<&[bool]>,
    laying: Laying,
) -> Vec<Chart> {
    let before = uvs.to_vec();
    let pins = held.map(|held| Pins { held, uvs: &before });
    let laid = unfold(mesh, faces, cuts, laying.may_cut, pins);
    let pinned = |chart: &Chart| pins.map(|pins| pins.of(chart)).unwrap_or_default();
    let everything: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let known = density(mesh, &everything, &before);
    let is_alone = known.is_none() || faces.len() == mesh.face_count();
    if is_alone && laid.iter().all(|(chart, _)| pinned(chart).is_empty()) {
        let (charts, mut places): (Vec<Chart>, Vec<Vec<Vec2>>) = laid.into_iter().unzip();
        pack(&mut places, laying.packing);
        for (chart, places) in charts.iter().zip(&places) {
            chart.write(places, uvs);
        }
        return charts;
    }
    let scale = known.unwrap_or(1.0);
    laid.into_iter()
        .map(|(chart, mut places)| {
            let pinned = pinned(&chart);
            if !Pins::give_size(&pinned) {
                let (from, to) = match pinned.first() {
                    Some(&(place, at)) => (places[place], at),
                    None => (middle(&places), middle(&chart.read(&before))),
                };
                for place in &mut places {
                    *place = to + (*place - from) * scale;
                }
            }
            chart.write(&places, uvs);
            chart
        })
        .collect()
}
