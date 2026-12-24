use glam::{Vec2, Vec3};
use modeler_figure::rotation;
use rikka_mesh_build::{
    Cap, Filling, Frame, Ring, Sheet, frames_along, loft, resampled, revolve, tube,
};
use rikka_polymesh::Polymesh;
use rikka_rk3d::{ElementRef, PartRef};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Attach, Bench};
use crate::rig;
use crate::step::Act;
use crate::value::{Along, words};
use crate::weights;

const SIDES: usize = 24;
const TUBE_SIDES: usize = 8;
const MOST_SIDES: usize = 512;

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum End {
    #[default]
    Open,
    Grid,
    Fan,
    Polygon,
}

impl End {
    fn cap(self) -> Cap {
        match self {
            End::Open => Cap::Open,
            End::Grid => Cap::Filled(Filling::Grid),
            End::Fan => Cap::Filled(Filling::Fan),
            End::Polygon => Cap::Filled(Filling::Polygon),
        }
    }
}

fn sides(asked: Option<usize>, usual: usize) -> Told<usize> {
    match asked.unwrap_or(usual) {
        sides if (3..=MOST_SIDES).contains(&sides) => Ok(sides),
        sides => Err(format!("`sides` is {sides}; give 3 to {MOST_SIDES}")),
    }
}

fn built(bench: &Bench, place: &PartRef, sheet: &Sheet) -> Told<Polymesh> {
    sheet.build(&bench.uv_name(place)).map_err(words)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionAt {
    at: Option<Vec3>,
    width: Option<f32>,
    depth: Option<f32>,
    #[serde(default = "ellipse")]
    roundness: f32,
    #[serde(default)]
    turn: Vec3,
    points: Option<Vec<Vec3>>,
}

fn ellipse() -> f32 {
    2.0
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Loft {
    part: PartRef,
    sections: Vec<SectionAt>,
    rows: Option<usize>,
    sides: Option<usize>,
    #[serde(default)]
    start: End,
    #[serde(default)]
    end: End,
    #[serde(default)]
    open: bool,
    #[serde(flatten)]
    attach: Attach,
}

fn is_turned_in(rows: &[Vec<Vec3>]) -> bool {
    let middle = |row: &[Vec3]| row.iter().sum::<Vec3>() / row.len() as f32;
    let mut score = 0.0;
    for pair in rows.windows(2) {
        let along = middle(&pair[1]) - middle(&pair[0]);
        let row = if pair[0].len() > 2 {
            &pair[0]
        } else {
            &pair[1]
        };
        let center = middle(row);
        let area: Vec3 = (0..row.len())
            .map(|at| (row[at] - center).cross(row[(at + 1) % row.len()] - center))
            .sum();
        score += area.dot(along);
    }
    score < 0.0
}

impl Act for Loft {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = sides(self.sides, SIDES)?;
        let middles: Vec<Vec3> = self
            .sections
            .iter()
            .enumerate()
            .map(|(index, section)| match (&section.points, section.at) {
                (Some(points), _) if !points.is_empty() => {
                    Ok(points.iter().sum::<Vec3>() / points.len() as f32)
                }
                (_, Some(at)) => Ok(at),
                _ => Err(format!("section {index} needs `at` or `points`")),
            })
            .collect::<Told<_>>()?;
        if middles.len() < 2 {
            return Err("give at least 2 sections".to_owned());
        }
        let frames = frames_along(&middles, None, false);
        let mut rows: Vec<Vec<Vec3>> = Vec::new();
        for (section, frame) in self.sections.iter().zip(&frames) {
            if let Some(points) = &section.points {
                rows.push(match points.len() {
                    1 => points.clone(),
                    _ => resampled(points, count, !self.open).map_err(words)?,
                });
                continue;
            }
            let width = section.width.or(section.depth).unwrap_or(0.0);
            let depth = section.depth.unwrap_or(width);
            if width <= 0.0 && depth <= 0.0 {
                rows.push(vec![frame.origin]);
                continue;
            }
            let ring = Ring {
                width,
                depth,
                roundness: section.roundness,
            };
            let frame = Frame {
                turn: rotation(section.turn) * frame.turn,
                ..*frame
            };
            let span = if self.open { count - 1 } else { count } as f32;
            rows.push(
                (0..count)
                    .map(|side| frame.place(ring.point(side as f32 / span)))
                    .collect(),
            );
        }
        if !self.open && is_turned_in(&rows) {
            rows.iter_mut().for_each(|row| row.reverse());
        }
        let sheet = loft(
            &rows,
            self.rows,
            !self.open,
            self.start.cap(),
            self.end.cap(),
        )
        .map_err(words)?;
        let made = built(bench, &self.part, &sheet)?;
        bench.add(&self.part, made, &self.attach)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Tube {
    part: PartRef,
    path: Vec<Vec3>,
    width: Along,
    depth: Option<Along>,
    #[serde(default = "ellipse")]
    roundness: f32,
    up: Option<Vec3>,
    rows: Option<usize>,
    sides: Option<usize>,
    #[serde(default)]
    closed: bool,
    #[serde(default)]
    start: End,
    #[serde(default)]
    end: End,
    #[serde(flatten)]
    attach: Attach,
}

fn outline(width: f32, depth: f32, roundness: f32, sides: usize) -> Vec<Vec2> {
    let ring = Ring {
        width: width.max(0.0),
        depth: depth.max(0.0),
        roundness,
    };
    (0..sides)
        .map(|side| ring.point(side as f32 / sides as f32))
        .collect()
}

fn rows_along(path: &[Vec3], asked: Option<usize>, closed: bool) -> Told<Vec<Vec3>> {
    let usual = (path.len() * 3).clamp(4, 64);
    resampled(path, asked.unwrap_or(usual), closed).map_err(words)
}

impl Act for Tube {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = sides(self.sides, TUBE_SIDES)?;
        let path = rows_along(&self.path, self.rows, self.closed)?;
        let section = |share: f32| {
            let width = self.width.at(share);
            let depth = self.depth.as_ref().map_or(width, |depth| depth.at(share));
            outline(width, depth, self.roundness, count)
        };
        let sheet = tube(
            &path,
            self.up,
            self.closed,
            &section,
            self.start.cap(),
            self.end.cap(),
        );
        let made = built(bench, &self.part, &sheet)?;
        bench.add(&self.part, made, &self.attach)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Revolve {
    part: PartRef,
    outline: Vec<Vec2>,
    #[serde(default)]
    at: Vec3,
    #[serde(default)]
    turn: Vec3,
    sides: Option<usize>,
    #[serde(default)]
    closed: bool,
    #[serde(flatten)]
    attach: Attach,
}

fn placed(mut mesh: Polymesh, at: Vec3, turn: Vec3) -> Polymesh {
    mesh.transform(&glam::Mat4::from_rotation_translation(rotation(turn), at));
    mesh
}

impl Act for Revolve {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = sides(self.sides, SIDES)?;
        let sheet = revolve(&self.outline, Vec3::ZERO, count, self.closed);
        let mut made = built(bench, &self.part, &sheet)?;
        let rises = match (self.outline.first(), self.outline.last()) {
            (Some(first), Some(last)) if !self.closed => last.y >= first.y,
            _ => signed_area(&self.outline) >= 0.0,
        };
        if !rises {
            made.flip_faces();
        }
        bench.add(&self.part, placed(made, self.at, self.turn), &self.attach)
    }
}

fn signed_area(points: &[Vec2]) -> f32 {
    (0..points.len())
        .map(|at| points[at].perp_dot(points[(at + 1) % points.len()]))
        .sum::<f32>()
        * 0.5
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Block {
    part: PartRef,
    at: Vec3,
    size: Vec3,
    #[serde(default)]
    turn: Vec3,
    #[serde(default)]
    round: f32,
    segments: Option<u32>,
    #[serde(flatten)]
    attach: Attach,
}

const CUBE: [[u32; 4]; 6] = [
    [0, 4, 6, 2],
    [1, 3, 7, 5],
    [0, 1, 5, 4],
    [2, 6, 7, 3],
    [0, 2, 3, 1],
    [4, 5, 7, 6],
];

impl Act for Block {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if self.size.min_element() <= 0.0 {
            return Err("`size` needs three positive lengths".to_owned());
        }
        let half = self.size * 0.5;
        let corners = (0..8u32).map(|corner| {
            let side = |bit: u32| if corner & bit == 0 { -1.0 } else { 1.0 };
            half * Vec3::new(side(1), side(2), side(4))
        });
        let mut made = Polymesh::from_polygons(corners.collect(), CUBE);
        let uvs = (0..made.corner_count())
            .map(|corner| Vec2::new(f32::from(corner % 4 % 3 != 0), f32::from(corner % 4 > 1)))
            .collect();
        made.add_uv_map(bench.uv_name(&self.part), uvs);
        if self.round > 0.0 {
            let width = self.round.min(half.min_element() * 0.98);
            made = crate::mesh::beveled(&made, |_| true, width, self.segments.unwrap_or(2))?;
        } else {
            made.set_smooth(false, false);
        }
        bench.add(&self.part, placed(made, self.at, self.turn), &self.attach)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Ball {
    part: PartRef,
    at: Vec3,
    size: Vec3,
    #[serde(default)]
    turn: Vec3,
    sides: Option<usize>,
    #[serde(flatten)]
    attach: Attach,
}

impl Act for Ball {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = sides(self.sides, SIDES)?;
        let rings = (count / 2).max(3);
        let outline: Vec<Vec2> = (0..=rings)
            .map(|ring| {
                let angle = std::f32::consts::PI * ring as f32 / rings as f32;
                let radius = if ring % rings == 0 { 0.0 } else { angle.sin() };
                Vec2::new(radius * 0.5, -angle.cos() * 0.5)
            })
            .collect();
        let sheet = revolve(&outline, Vec3::ZERO, count, false);
        let mut made = built(bench, &self.part, &sheet)?;
        for position in &mut made.positions {
            *position *= self.size;
        }
        bench.add(&self.part, placed(made, self.at, self.turn), &self.attach)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Plate {
    part: PartRef,
    outline: Vec<Vec2>,
    at: Vec3,
    #[serde(default)]
    turn: Vec3,
    thickness: f32,
    #[serde(default)]
    round: f32,
    segments: Option<u32>,
    #[serde(flatten)]
    attach: Attach,
}

impl Act for Plate {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let mut points = self.outline.clone();
        points.dedup();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() < 3 || self.thickness <= 0.0 {
            return Err("give an outline of 3 points or more and a `thickness`".to_owned());
        }
        if signed_area(&points) < 0.0 {
            points.reverse();
        }
        let count = points.len() as u32;
        let half = self.thickness * 0.5;
        let positions: Vec<Vec3> = [-half, half]
            .into_iter()
            .flat_map(|z| points.iter().map(move |point| point.extend(z)))
            .collect();
        let mut faces: Vec<Vec<u32>> = vec![
            (0..count).rev().collect(),
            (0..count).map(|point| point + count).collect(),
        ];
        faces.extend((0..count).map(|side| {
            let next = (side + 1) % count;
            vec![side, next, next + count, side + count]
        }));
        let mut made = Polymesh::from_polygons(positions, faces);
        let (low, high) = points
            .iter()
            .fold((points[0], points[0]), |(low, high), point| {
                (low.min(*point), high.max(*point))
            });
        let span = (high - low).max_element().max(1e-6);
        let uvs = made
            .corner_verts
            .iter()
            .map(|&point| (points[(point % count) as usize] - low) / span)
            .collect();
        made.add_uv_map(bench.uv_name(&self.part), uvs);
        if self.round > 0.0 {
            let top: Vec<f32> = made.positions.iter().map(|position| position.z).collect();
            let is_rim = |[a, b]: [u32; 2]| (top[a as usize] - top[b as usize]).abs() < half;
            let width = self.round.min(half * 0.98);
            made = crate::mesh::beveled(&made, is_rim, width, self.segments.unwrap_or(2))?;
        } else {
            made.sharpen_by_angle(40f32.to_radians(), false);
        }
        bench.add(&self.part, placed(made, self.at, self.turn), &self.attach)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Strand {
    path: Vec<Vec3>,
    width: Option<Along>,
    depth: Option<Along>,
    up: Option<Vec3>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Strands {
    part: PartRef,
    strands: Vec<Strand>,
    width: Option<Along>,
    depth: Option<Along>,
    rows: Option<usize>,
    sides: Option<usize>,
    bones: Option<usize>,
    root: Option<String>,
    #[serde(flatten)]
    attach: Attach,
}

const STRAND: [f32; 5] = [0.6, 1.0, 0.95, 0.6, 0.0];
const STRAND_WIDTH: f32 = 0.035;
const FLATNESS: f32 = 0.4;

impl Act for Strands {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = sides(self.sides, 6)?;
        let usual = Along::Each(STRAND.map(|share| share * STRAND_WIDTH).to_vec());
        let mut made = Polymesh::new();
        let mut ends = Vec::new();
        for strand in &self.strands {
            let path = rows_along(&strand.path, self.rows.or(Some(10)), false)?;
            let width = strand
                .width
                .as_ref()
                .or(self.width.as_ref())
                .unwrap_or(&usual);
            let depth = strand.depth.as_ref().or(self.depth.as_ref());
            let section = |share: f32| {
                let width = width.at(share);
                let depth = depth.map_or(width * FLATNESS, |depth| depth.at(share));
                outline(width, depth.min(width.max(depth)), 2.0, count)
            };
            let up = strand.up.or_else(|| away_from_head(bench, &strand.path));
            let sheet = tube(
                &path,
                up,
                false,
                &section,
                Cap::Filled(Filling::Fan),
                Cap::Open,
            );
            made.append(&built(bench, &self.part, &sheet)?);
            ends.push(made.point_count());
        }
        let one_side = made.point_count();
        let known = bench.document.part(&self.part);
        let before = known.map_or(0, |part| part.edited_mesh().point_count());
        bench.add(&self.part, made, &self.attach)?;
        let Some(bones) = self.bones else {
            return Ok(());
        };
        let sides: &[f32] = match self.attach.is_mirrored() {
            true => &[1.0, -1.0],
            false => &[1.0],
        };
        let mut chains = Vec::new();
        for (index, strand) in self.strands.iter().enumerate() {
            let points = index.checked_sub(1).map_or(0, |last| ends[last])..ends[index];
            for (side, flip) in sides.iter().enumerate() {
                let start = before + side * one_side;
                let path = strand
                    .path
                    .iter()
                    .map(|at| *at * Vec3::new(*flip, 1.0, 1.0));
                let (chain, line) = self.chain(bench, &path.collect::<Vec<_>>(), bones)?;
                chains.push((points.start + start..points.end + start, chain, line));
            }
        }
        bench.rework(&self.part, None, |mesh, _| {
            let positions = mesh.positions.clone();
            let mut hangs: Vec<Option<usize>> = vec![None; positions.len()];
            for (index, (points, _, _)) in chains.iter().enumerate() {
                hangs[points.clone()].fill(Some(index));
            }
            let marked: Vec<bool> = hangs.iter().map(Option::is_some).collect();
            weights::set_rows(mesh, &self.part, &marked, |point| {
                let (_, chain, line) = &chains[hangs[point]?];
                Some(rig::along_chain(chain, line, positions[point]))
            });
            Ok(())
        })
    }
}

fn away_from_head(bench: &Bench, path: &[Vec3]) -> Option<Vec3> {
    let bones = bench.bones();
    let head = bones.get(bones.human(rikka_model_core::HumanBone::Head)?)?;
    let middle = head.head() + Vec3::Y * 0.1;
    let along = (*path.last()? - *path.first()?).try_normalize()?;
    let out = path[path.len() / 2] - middle;
    (out - along * out.dot(along)).try_normalize()
}

impl Strands {
    /// Adds the bones of one strand, and answers them with the line they run along.
    fn chain(
        &self,
        bench: &mut Bench,
        path: &[Vec3],
        bones: usize,
    ) -> Told<(Vec<ElementRef>, Vec<Vec3>)> {
        let root = self.root.as_deref().unwrap_or("head");
        let number = bench.part(&self.part)?.definition.swings.len() + 1;
        let stem = format!("{}-{number}", self.part.part);
        let chain = rig::make_chain(bench, &self.part, &stem, root, path, bones)?;
        rig::make_swing(bench, &self.part, &chain, &rig::SwingValues::default())?;
        let line = rig::chain_line(&bench.bones(), &chain);
        Ok((chain, line))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Raw {
    part: PartRef,
    points: Vec<Vec3>,
    faces: Vec<Vec<u32>>,
    #[serde(flatten)]
    attach: Attach,
}

impl Act for Raw {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let count = self.points.len();
        for (index, face) in self.faces.iter().enumerate() {
            let mut sorted = face.clone();
            sorted.sort_unstable();
            sorted.dedup();
            if face.len() < 3 || sorted.len() != face.len() {
                return Err(format!("face {index} needs 3 or more different points"));
            }
            if sorted.last().is_some_and(|last| *last as usize >= count) {
                return Err(format!("face {index} names a point past {}", count - 1));
            }
        }
        let mut made = Polymesh::from_polygons(self.points.clone(), &self.faces);
        made.validate().map_err(words)?;
        let blank = vec![Vec2::ZERO; made.corner_count()];
        made.add_uv_map(bench.uv_name(&self.part), blank);
        bench.note(format!(
            "{} has faces without a UV layout; unwrap it",
            self.part
        ));
        bench.add(&self.part, made, &self.attach)
    }
}
