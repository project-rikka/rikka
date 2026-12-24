use glam::{Vec2, Vec3};
use rikka_mesh_build::edge_loop;
use rikka_rk3d::{Key, PartRef};
use rikka_uv_unwrap::{
    FOLD, Laying, Packing, Quality, cut_between, cut_folds, lay_out, seam_through,
};
use serde::Deserialize;

use crate::Told;
use crate::bench::Bench;
use crate::mesh::nearest_edge;
use crate::step::Act;
use crate::wheres::{Where, nearest_point, region_mask};

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Unwrap {
    part: PartRef,
    uv: Option<Key>,
    #[serde(default = "steep")]
    angle: f32,
    charts: Option<Vec<Key>>,
    #[serde(default = "narrow")]
    margin: f32,
    #[serde(default)]
    seams_only: bool,
}

fn steep() -> f32 {
    FOLD
}

fn narrow() -> f32 {
    0.006
}

impl Act for Unwrap {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let uv = match &self.uv {
            Some(uv) => uv.to_string(),
            None => bench.uv_name(&self.part),
        };
        let mut note = String::new();
        bench.rework(&self.part, None, |mesh, _| {
            let mut cuts = mesh.uv_seams().map(<[bool]>::to_vec);
            let cuts = cuts.get_or_insert_with(|| vec![false; mesh.edge_count()]);
            let regions: Vec<Vec<bool>> = self
                .charts
                .iter()
                .flatten()
                .map(|region| {
                    region_mask(mesh, region)
                        .map(<[bool]>::to_vec)
                        .ok_or_else(|| format!("{} has no region \"{region}\"", self.part))
                })
                .collect::<Told<_>>()?;
            let angle = (!self.seams_only).then_some(self.angle);
            cut_folds(mesh, cuts, angle, |_| true);
            cut_between(mesh, cuts, |a, b| {
                regions.iter().any(|region| region[a] != region[b])
            });
            let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
            let laying = Laying {
                may_cut: !self.seams_only,
                packing: Packing {
                    margin: self.margin.clamp(0.0, 0.1),
                    turns: true,
                },
            };
            let mut uvs = match mesh.uv_map(&uv) {
                Some(values) => values.to_vec(),
                None => vec![Vec2::ZERO; mesh.corner_count()],
            };
            let charts = lay_out(mesh, &faces, cuts, &mut uvs, mesh.uv_pins(&uv), laying);
            let quality = Quality::of(mesh, &faces, &uvs);
            note = format!(
                "{} lies in {} charts over {:.0} % of the square, stretched {:.2}×",
                self.part,
                charts.len(),
                quality.covered * 100.0,
                quality.stretch
            );
            match mesh.uv_map_mut(&uv) {
                Some(values) => values.copy_from_slice(&uvs),
                None => mesh.add_uv_map(uv, uvs),
            }
            Ok(())
        })?;
        bench.note(note);
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Seam {
    part: PartRef,
    path: Option<Vec<Vec3>>,
    around: Option<Vec3>,
    along: Option<Vec3>,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    #[serde(default)]
    clear: bool,
}

impl Act for Seam {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let mut edges = Vec::new();
            if let Some(path) = &self.path {
                let points: Vec<u32> = path
                    .iter()
                    .filter_map(|&at| nearest_point(mesh, at, |_| true))
                    .map(|point| point as u32)
                    .collect();
                edges =
                    seam_through(mesh, &points).ok_or("`path` leaps between separate pieces")?;
            }
            if let Some(around) = self.around {
                let edge = nearest_edge(mesh, around, self.along).ok_or("no edge lies there")?;
                edges.extend(edge_loop(mesh, edge));
            }
            if edges.is_empty() && !self.clear {
                return Err("give `path` or `around`".to_owned());
            }
            let is_everything = edges.is_empty();
            let listed: Vec<[u32; 2]> = mesh.edges.clone();
            let seams = mesh.uv_seams_mut();
            for edge in edges {
                seams[edge as usize] = !self.clear;
            }
            if is_everything {
                for (seam, edge) in seams.iter_mut().zip(listed) {
                    *seam &= !edge.iter().all(|&point| chosen.points[point as usize]);
                }
            }
            Ok(())
        })
    }
}
